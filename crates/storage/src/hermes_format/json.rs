//! JSON in cells.

use ferrmes_types::{Json, JsonError, JsonObject};
use rusqlite::types::ValueRef;

/// `json.loads(cell)`. A value that is no text and no bytes is no JSON.
pub(crate) fn from_cell(cell: ValueRef<'_>) -> Result<Json, JsonError> {
    match cell {
        ValueRef::Text(text) => Json::parse(str::from_utf8(text).map_err(|_| JsonError::NotText)?),
        ValueRef::Blob(bytes) => Json::parse_bytes(bytes),
        ValueRef::Null | ValueRef::Integer(_) | ValueRef::Real(_) => Err(JsonError::NoText),
    }
}

/// Hermes writes a line to its log if a text is not JSON, and goes on. The other errors of Python stop its work.
pub(crate) fn or_warn(
    json: Result<Json, JsonError>,
    warn: impl FnOnce(),
) -> Result<Option<Json>, JsonError> {
    match json {
        Err(JsonError::Syntax { .. } | JsonError::NoText) => {
            warn();
            Ok(None)
        }
        json => json.map(Some),
    }
}

/// The JSON of an object, or nothing for an empty one: Hermes leaves its cell empty.
pub(crate) fn object_if_any(object: &JsonObject) -> Option<Json> {
    (!object.is_empty()).then(|| object.into())
}

/// `bool(json)`: Python counts zero, an empty text and an empty list as false.
pub(crate) fn is_truthy(json: &Json) -> bool {
    match json.as_str() {
        "null" | "false" | "\"\"" | "[]" | "{}" => false,
        _ => json.to_i64() != Some(0) && json.to_f64() != Some(0.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn python_counts_zero_and_empty_values_as_false() {
        for (json, expected) in [
            ("null", false),
            ("false", false),
            ("true", true),
            ("0", false),
            ("-0.0", false),
            ("7", true),
            ("0.5", true),
            ("NaN", true),
            (r#""""#, false),
            (r#""0""#, true),
            ("[]", false),
            ("[0]", true),
            ("{ }", false),
            (r#"{"a": 0}"#, true),
        ] {
            assert_eq!(is_truthy(&Json::parse(json).unwrap()), expected, "{json}");
        }
    }
}
