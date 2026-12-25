//! Before version 18, only `sessions/sessions.json` said which person and which chat app a chat belongs to.

use std::{fs, io, path::Path, str::Utf8Error};

use ferrmes_types::{Json, JsonObject, Wtf8};
use rusqlite::{Connection, types::Value as Cell};

use crate::{
    error::{is_lock, sqlite_message},
    hermes_format::{json::is_truthy, os_error, repr::float_repr},
};

use super::skip;

/// Why the copy stops. The chats before the wrong one keep their new values.
enum Stop {
    Sqlite(rusqlite::Error),
    Other(String),
}

impl From<rusqlite::Error> for Stop {
    fn from(error: rusqlite::Error) -> Self {
        Self::Sqlite(error)
    }
}

/// Fills the empty columns of the chats with the values from the list. The gateway can start without them, so only a
/// program that holds the file stops the open.
pub(super) fn copy(conn: &Connection, folder: &Path) -> rusqlite::Result<()> {
    let reason = match copy_all(conn, &folder.join("sessions").join("sessions.json")) {
        Ok(()) => return Ok(()),
        Err(Stop::Sqlite(error)) if is_lock(&error) => return Err(error),
        Err(Stop::Sqlite(error)) => sqlite_message(&error),
        Err(Stop::Other(reason)) => reason,
    };
    skip(18, &reason);
    Ok(())
}

fn copy_all(conn: &Connection, path: &Path) -> Result<(), Stop> {
    let text = match fs::read(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        text => text.map_err(|error| Stop::Other(os_error(&error, &[path])))?,
    };
    let text = str::from_utf8(&text).map_err(|error| Stop::Other(utf8_error(&text, error)))?;
    // Python reads each end of a line in this form, and its errors count the characters.
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let list = Json::parse(&text).map_err(|error| Stop::Other(error.to_string()))?;
    let Some(list) = list.to_object() else {
        return Ok(());
    };
    for (key, entry) in list.iter() {
        if !key.starts_with("_")
            && let Some(entry) = entry.to_object()
        {
            copy_chat(conn, key, &entry)?;
        }
    }
    Ok(())
}

fn copy_chat(conn: &Connection, key: &Wtf8, entry: &JsonObject) -> Result<(), Stop> {
    let known = |name| entry.get(name).filter(|value| is_truthy(value));
    let Some(id) = known("session_id") else {
        return Ok(());
    };
    let origin = entry.get("origin").and_then(Json::to_object);
    let origin_text = origin.as_ref().map(Json::from);
    let of_origin = |name| origin.as_ref().and_then(|origin| origin.get(name));
    let is_closed = known("expiry_finalized")
        .or(known("memory_flushed"))
        .is_some();
    let session_key = match known("session_key") {
        Some(session_key) => to_cell(1, Some(session_key)),
        None => text_to_cell(key),
    }?;
    let values = [
        session_key,
        to_cell(2, of_origin("chat_id"))?,
        to_cell(3, entry.get("chat_type"))?,
        to_cell(4, of_origin("thread_id"))?,
        to_cell(5, entry.get("display_name"))?,
        origin_text.map_or(Cell::Null, |origin| Cell::Text(origin.as_str().to_owned())),
        Cell::Integer(is_closed.into()),
        id_to_cell(id)?,
    ];
    conn.prepare_cached(
        "UPDATE sessions
         SET session_key = COALESCE(session_key, ?), chat_id = COALESCE(chat_id, ?), chat_type = COALESCE(chat_type, ?),
             thread_id = COALESCE(thread_id, ?), display_name = COALESCE(display_name, ?),
             origin_json = COALESCE(origin_json, ?),
             expiry_finalized = CASE WHEN COALESCE(expiry_finalized, 0) = 0 AND ? = 1 THEN 1 ELSE expiry_finalized END
         WHERE id = ?",
    )?
    .execute(rusqlite::params_from_iter(values))?;
    Ok(())
}

/// The error of Python for bytes that are no text.
fn utf8_error(bytes: &[u8], error: Utf8Error) -> String {
    let start = error.valid_up_to();
    let damage = &bytes[start..];
    let (length, reason) = match (error.error_len(), damage) {
        (None, _) => (damage.len(), "unexpected end of data"),
        (Some(_), [0x80..0xC2 | 0xF5.., ..]) => (1, "invalid start byte"),
        (Some(length), _) => (length, "invalid continuation byte"),
    };
    let what = match damage {
        [byte, ..] if length == 1 => format!("byte 0x{byte:02x} in position {start}"),
        _ => format!("bytes in position {start}-{}", start + length - 1),
    };
    format!("'utf-8' codec can't decode {what}: {reason}")
}

/// `str(id)`. An id that is a list or an object is the id of no chat.
fn id_to_cell(id: &Json) -> Result<Cell, Stop> {
    if let Some(text) = id.to_text() {
        return text_to_cell(&text);
    }
    Ok(Cell::Text(match id.as_str() {
        "true" => "True".to_owned(),
        text => id.to_f64().map_or_else(|| text.to_owned(), float_repr),
    }))
}

/// The value that Python gives to `SQLite`, or the error of Python. `place` is the number of the value in the statement.
fn to_cell(place: usize, value: Option<&Json>) -> Result<Cell, Stop> {
    let Some(value) = value else {
        return Ok(Cell::Null);
    };
    if let Some(text) = value.to_text() {
        return text_to_cell(&text);
    }
    if let Some(number) = value.to_f64() {
        return Ok(Cell::Real(number));
    }
    let kind = match value.as_str() {
        "null" => return Ok(Cell::Null),
        "true" => return Ok(Cell::Integer(1)),
        "false" => return Ok(Cell::Integer(0)),
        text if text.starts_with('[') => "list",
        text if text.starts_with('{') => "dict",
        _ => {
            return value.to_i64().map(Cell::Integer).ok_or_else(|| {
                Stop::Other("Python int too large to convert to SQLite INTEGER".to_owned())
            });
        }
    };
    Err(Stop::Other(format!(
        "Error binding parameter {place}: type '{kind}' is not supported"
    )))
}

/// `SQLite` cannot keep half of a surrogate pair.
fn text_to_cell(text: &Wtf8) -> Result<Cell, Stop> {
    let mut halves = text
        .code_points()
        .enumerate()
        .filter(|(_, point)| point.to_char().is_none());
    let Some((first, half)) = halves.next() else {
        return Ok(Cell::Text(text.to_string()));
    };
    let last = halves
        .zip(first + 1..)
        .take_while(|((place, _), expected)| place == expected)
        .last()
        .map(|((place, _), _)| place);
    let what = match last {
        Some(last) => format!("characters in position {first}-{last}"),
        None => format!("character '\\u{:x}' in position {first}", half.to_u32()),
    };
    Err(Stop::Other(format!(
        "'utf-8' codec can't encode {what}: surrogates not allowed"
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bytes_that_are_no_text_have_the_error_of_python() {
        for (bytes, expected) in [
            (&b"a\x80"[..], "byte 0x80 in position 1: invalid start byte"),
            (b"\xf5", "byte 0xf5 in position 0: invalid start byte"),
            (
                b"ab\xc3(",
                "byte 0xc3 in position 2: invalid continuation byte",
            ),
            (
                b"\xed\xa0\x80",
                "byte 0xed in position 0: invalid continuation byte",
            ),
            (
                b"\xf0\x9f\x98(",
                "bytes in position 0-2: invalid continuation byte",
            ),
            (b"\xc3", "byte 0xc3 in position 0: unexpected end of data"),
            (
                b"x\xe2\x82",
                "bytes in position 1-2: unexpected end of data",
            ),
        ] {
            let error = str::from_utf8(bytes).unwrap_err();
            let expected = format!("'utf-8' codec can't decode {expected}");
            assert_eq!(utf8_error(bytes, error), expected);
        }
    }

    /// The errors are those of Python and of its module `sqlite3`.
    #[test]
    fn a_wrong_value_has_the_error_of_python() {
        for (json, expected) in [
            (
                "[1]",
                "Error binding parameter 3: type 'list' is not supported",
            ),
            (
                r#"{"a": 1}"#,
                "Error binding parameter 3: type 'dict' is not supported",
            ),
            (
                "9223372036854775808",
                "Python int too large to convert to SQLite INTEGER",
            ),
            (
                r#""a\ud83d""#,
                r"'utf-8' codec can't encode character '\ud83d' in position 1: surrogates not allowed",
            ),
            (
                r#""\ud83d\ud83da\ud83d""#,
                "'utf-8' codec can't encode characters in position 0-1: surrogates not allowed",
            ),
            (
                r#""é\ude00 \ude00""#,
                r"'utf-8' codec can't encode character '\ude00' in position 1: surrogates not allowed",
            ),
        ] {
            let cell = to_cell(3, Some(&Json::parse(json).unwrap()));
            assert!(
                matches!(cell, Err(Stop::Other(error)) if error == expected),
                "{json}"
            );
        }
    }
}
