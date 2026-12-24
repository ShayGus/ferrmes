//! The content of a message in its cell.

use ferrmes_types::Content;
use rusqlite::types::Value as Cell;
use tracing::warn;

use super::{
    json,
    repr::{float_repr, str_or_none_repr, str_repr},
};

/// Marks a content that is JSON and not text, for example a text with a picture.
const JSON_PREFIX: &str = "\0json:";

pub(crate) fn content_to_cell(content: &Content) -> serde_json::Result<Cell> {
    Ok(match content {
        Content::Empty => Cell::Null,
        Content::Text(text) if !text.starts_with(JSON_PREFIX) => Cell::Text(text.clone()),
        // A text that looks like marked JSON is marked too, so that a read gives the same text back.
        Content::Text(_) | Content::Parts(_) | Content::Object(_) => {
            Cell::Text(format!("{JSON_PREFIX}{}", json::to_string(content)?))
        }
        Content::Bool(is_true) => Cell::Integer((*is_true).into()),
        Content::Number(number) => match (number.as_i64(), number.as_f64()) {
            (Some(number), _) => Cell::Integer(number),
            (None, Some(number)) => Cell::Real(number),
            (None, None) => Cell::Text(number.to_string()),
        },
    })
}

/// Text that is marked as JSON but damaged stays as it is.
pub(crate) fn content_from_text(text: String) -> Content {
    let Some(json) = text.strip_prefix(JSON_PREFIX) else {
        return Content::Text(text);
    };
    match json::from_str::<serde_json::Value>(json) {
        Ok(value) => value.into(),
        Err(error) => {
            warn!(%error, "the stored content is damaged, so it stays as it is");
            Content::Text(text)
        }
    }
}

/// `repr` of the content, as Hermes takes it for the display identity: a structured one counts as its stored text.
pub(crate) fn content_repr(content: &Content, cell: &Cell) -> String {
    match (content, cell) {
        (Content::Bool(true), _) => "True".to_owned(),
        (Content::Bool(false), _) => "False".to_owned(),
        (_, Cell::Text(text)) => str_repr(text),
        (_, Cell::Integer(number)) => number.to_string(),
        (_, Cell::Real(number)) => float_repr(*number),
        (_, Cell::Null | Cell::Blob(_)) => str_or_none_repr(None),
    }
}
