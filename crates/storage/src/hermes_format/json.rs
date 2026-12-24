//! JSON in cells.

use ferrmes_types::{Json, JsonError, JsonObject};
use rusqlite::types::ValueRef;
use tracing::warn;

use super::LOG;

/// `json.loads(cell)`. A value that is no text and no bytes is no JSON.
pub(crate) fn from_cell(cell: ValueRef<'_>) -> Result<Json, JsonError> {
    match cell {
        ValueRef::Text(text) => Json::parse(str::from_utf8(text).map_err(|_| JsonError::NotText)?),
        ValueRef::Blob(bytes) => Json::parse_bytes(bytes),
        ValueRef::Null | ValueRef::Integer(_) | ValueRef::Real(_) => Err(JsonError::Syntax),
    }
}

/// Hermes writes a line to its log if a text is not JSON, and goes on. The other errors of Python stop its work.
pub(crate) fn or_warn(
    json: Result<Json, JsonError>,
    warning: &'static str,
) -> Result<Option<Json>, JsonError> {
    match json {
        Err(JsonError::Syntax) => {
            warn!(target: LOG, "{warning}");
            Ok(None)
        }
        json => json.map(Some),
    }
}

/// The JSON of an object, or nothing for an empty one: Hermes leaves its cell empty.
pub(crate) fn object_if_any(object: &JsonObject) -> Option<Json> {
    (!object.is_empty()).then(|| object.into())
}
