//! The content of a message in its cell.

use ferrmes_types::{Content, Json, JsonError};
use rusqlite::types::Value as Cell;

use crate::StoreError;

use super::{
    json,
    repr::{bytes_repr, float_repr, str_or_none_repr, str_repr},
};

/// Marks a content that is JSON and not text, for example a text with a picture.
const JSON_PREFIX: &str = "\0json:";

pub(crate) fn content_to_cell(content: &Content) -> Result<Cell, StoreError> {
    match content {
        Content::Empty => Ok(Cell::Null),
        Content::Text(text) => Ok(text_to_cell(text.clone())),
        Content::Json(json) => json_to_cell(json),
        Content::Bytes(bytes) => Ok(Cell::Blob(bytes.clone())),
    }
}

/// A text that looks like marked JSON is marked too, so that a read gives the same text back.
fn text_to_cell(text: String) -> Cell {
    if text.starts_with(JSON_PREFIX) {
        return marked(&Json::from(text.as_str()));
    }
    Cell::Text(text)
}

fn json_to_cell(json: &Json) -> Result<Cell, StoreError> {
    if let Some(text) = json.to_text() {
        // JSON has a form for half of a surrogate pair, but SQLite has none. Hermes puts U+FFFD in its place.
        return Ok(text_to_cell(text.into_string_lossy()));
    }
    if let Some(number) = json.to_i64() {
        return Ok(Cell::Integer(number));
    }
    if let Some(number) = json.to_f64() {
        return Ok(Cell::Real(number));
    }
    match json.as_str() {
        "null" => Ok(Cell::Null),
        "true" => Ok(Cell::Integer(1)),
        "false" => Ok(Cell::Integer(0)),
        text if text.starts_with(['[', '{']) => Ok(marked(json)),
        _ => Err(StoreError::ContentIntegerOutOfRange),
    }
}

fn marked(json: &Json) -> Cell {
    Cell::Text(format!("{JSON_PREFIX}{json}"))
}

/// Text that is marked as JSON but damaged stays as it is.
pub(crate) fn content_from_text(
    text: String,
    warnings: &mut Vec<&'static str>,
) -> Result<Content, JsonError> {
    let Some(json) = text.strip_prefix(JSON_PREFIX) else {
        return Ok(Content::Text(text));
    };
    let json = json::or_warn(Json::parse(json), || {
        warnings.push("Failed to decode JSON-encoded message content; returning raw string");
    })?;
    Ok(json.map_or(Content::Text(text), Content::from))
}

/// `repr` of the content, as Hermes takes it for the display identity: a structured one counts as its stored text.
pub(crate) fn content_repr(content: &Content, cell: &Cell) -> String {
    match (content, cell) {
        (Content::Json(json), _) if json.as_str() == "true" => "True".to_owned(),
        (Content::Json(json), _) if json.as_str() == "false" => "False".to_owned(),
        (_, Cell::Text(text)) => str_repr(text.as_str()),
        (_, Cell::Integer(number)) => number.to_string(),
        (_, Cell::Real(number)) => float_repr(*number),
        (_, Cell::Blob(bytes)) => bytes_repr(bytes),
        (_, Cell::Null) => str_or_none_repr::<str>(None),
    }
}
