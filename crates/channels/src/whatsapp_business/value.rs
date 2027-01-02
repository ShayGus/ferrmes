//! Reads the JSON of Meta as the Python code does. Meta can add a field or leave one out at any time.

use std::slice;

use serde_json::Value;

use crate::python::{json_str, json_type, strip, truth};

/// A value has another form than Meta says. The text is the one of Python.
#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub(super) struct WrongForm(pub(super) String);

/// `(value or {}).get(name)`. `Null`: there is none.
pub(super) fn get<'v>(value: &'v Value, name: &str) -> Result<&'v Value, WrongForm> {
    match value {
        Value::Object(fields) => Ok(fields.get(name).unwrap_or(&Value::Null)),
        value if !truth(value) => Ok(&Value::Null),
        other => Err(WrongForm(format!(
            "'{}' object has no attribute 'get'",
            json_type(other)
        ))),
    }
}

/// `value or []`, in a loop that leaves out each item that is no object.
pub(super) fn objects(value: &Value) -> Result<impl Iterator<Item = &Value>, WrongForm> {
    let items: &[Value] = match value {
        Value::Array(items) => items,
        // Python goes through the letters or the names, and none of them is an object.
        Value::String(_) | Value::Object(_) => &[],
        value if !truth(value) => &[],
        other => {
            return Err(WrongForm(format!(
                "'{}' object is not iterable",
                json_type(other)
            )));
        }
    };
    let items: slice::Iter<'_, Value> = items.iter();
    Ok(items.filter(|item| item.is_object()))
}

/// `str(value or "")`.
pub(super) fn text(value: Option<&Value>) -> String {
    value
        .filter(|value| truth(value))
        .map(json_str)
        .unwrap_or_default()
}

/// `str(value or "").strip()`.
pub(super) fn word(value: &Value) -> String {
    strip(&text(Some(value))).to_owned()
}
