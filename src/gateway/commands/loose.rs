//! Values as Python reads them where Hermes does not check their type.

use serde::{Deserialize, Deserializer};
use serde_json::Value;

/// Whether `if value:` runs.
pub(super) fn is_true(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(value) => *value,
        Value::Number(number) => number.as_f64() != Some(0.0),
        Value::String(text) => !text.is_empty(),
        Value::Array(items) => !items.is_empty(),
        Value::Object(fields) => !fields.is_empty(),
    }
}

/// The text of `str(value or "")`.
pub(super) fn text(value: &Value) -> String {
    match value {
        value if !is_true(value) => String::new(),
        Value::String(text) => text.clone(),
        Value::Bool(_) => "True".to_owned(),
        value => value.to_string(),
    }
}

/// A field that is a text or `None`. Some tests and old files have a number there.
pub(super) fn optional_text<'de, D: Deserializer<'de>>(
    from: D,
) -> Result<Option<String>, D::Error> {
    Ok(match Value::deserialize(from)? {
        Value::Null => None,
        Value::String(text) => Some(text),
        value => Some(value.to_string()),
    })
}

/// A field that counts as `true` or as `false`.
pub(super) fn truth<'de, D: Deserializer<'de>>(from: D) -> Result<bool, D::Error> {
    Value::deserialize(from).map(|value| is_true(&value))
}
