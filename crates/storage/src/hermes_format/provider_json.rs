use ferrmes_types::ProviderJson;
use serde_json::Value;

use super::json;

/// The text for the cell. A text is JSON already. An empty value leaves the cell empty.
pub(crate) fn provider_json_to_text(json: &ProviderJson) -> serde_json::Result<Option<String>> {
    match json {
        ProviderJson::Text(text) if text.is_empty() => Ok(None),
        ProviderJson::Text(text) => Ok(Some(text.clone())),
        ProviderJson::Value(value) if is_falsy(value) => Ok(None),
        ProviderJson::Value(value) => json::to_string(value).map(Some),
    }
}

/// `not value`: Python counts zero and `False` as empty too.
fn is_falsy(value: &Value) -> bool {
    match value {
        Value::Null => true,
        Value::Bool(is_true) => !is_true,
        Value::Number(number) => number.as_f64() == Some(0.0),
        Value::String(text) => text.is_empty(),
        Value::Array(items) => items.is_empty(),
        Value::Object(items) => items.is_empty(),
    }
}
