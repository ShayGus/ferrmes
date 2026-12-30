//! The answer of a tool: a JSON object as text, with the spaces of `json.dumps`.

use ferrmes_tools::{results::GUARDRAIL_REFUSAL_KEY, tool_error_with_extra, tool_result};
use serde_json::{Map, Value};

use crate::python::shown;

pub(crate) fn json(fields: Map<String, Value>) -> String {
    tool_result(&Value::Object(fields))
}

/// [`json`] with only ASCII signs, which is how `json.dumps` writes without `ensure_ascii=False`.
pub(crate) fn ascii_json(fields: Map<String, Value>) -> String {
    let mut out = String::new();
    // Only texts have other signs, so an escape is right wherever one stands.
    for ch in json(fields).chars() {
        if ch <= '~' {
            out.push(ch);
        } else {
            out.extend(
                ch.encode_utf16(&mut [0; 2])
                    .iter()
                    .map(|unit| format!("\\u{unit:04x}")),
            );
        }
    }
    out
}

/// `tool_error`
pub(crate) fn error(message: &str) -> String {
    ferrmes_tools::tool_error(&shown(message))
}

/// The refusal of a call that came too often. The mark says that no tool failed.
pub(crate) fn blocked<const N: usize>(message: &str, fields: [(&str, Value); N]) -> String {
    let mut extra = Map::new();
    for (name, value) in fields
        .into_iter()
        .chain([(GUARDRAIL_REFUSAL_KEY, true.into())])
    {
        extra.insert(name.to_owned(), value);
    }
    tool_error_with_extra(message, extra)
}
