//! Reads the cells of a row.
//!
//! `SQLite` can have a value of each type in each cell, and Python takes it as it is. Rust does not, so a damaged cell
//! counts as empty: it must not hide the rest of a chat. The log names the column but never the value, because a value
//! can be private.

use ferrmes_types::Timestamp;
use rusqlite::{Row, types::FromSql};
use serde::de::DeserializeOwned;
use tracing::warn;

use crate::hermes_format::json;

/// The value of a cell. `None` if it is empty or damaged.
pub(crate) fn value<T: FromSql>(row: &Row<'_>, column: &str) -> rusqlite::Result<Option<T>> {
    Option::column_result(row.get_ref(column)?).or_else(|error| {
        warn!(%error, column, "a stored value is damaged, so it is not used");
        Ok(None)
    })
}

/// An id. `None` also if the text is empty.
pub(crate) fn id<T: TryFrom<String>>(row: &Row<'_>, column: &str) -> rusqlite::Result<Option<T>> {
    let text = value::<String>(row, column)?;
    Ok(text.and_then(|text| T::try_from(text).ok()))
}

/// A time. `None` also if the number cannot be the time of a chat.
pub(crate) fn timestamp(row: &Row<'_>, column: &str) -> rusqlite::Result<Option<Timestamp>> {
    let Some(seconds) = value::<f64>(row, column)? else {
        return Ok(None);
    };
    match Timestamp::try_from(seconds) {
        Ok(time) => Ok(Some(time)),
        Err(error) => {
            warn!(%error, column, "a stored time is damaged, so it is not used");
            Ok(None)
        }
    }
}

/// The value of a JSON text. An empty or damaged cell gives the default.
pub(crate) fn json<T: DeserializeOwned + Default>(
    row: &Row<'_>,
    column: &str,
) -> rusqlite::Result<T> {
    let Some(text) = value::<String>(row, column)? else {
        return Ok(T::default());
    };
    // The error itself can have a part of the text in it.
    Ok(json::from_str(&text).unwrap_or_else(|_| {
        warn!(column, "a stored JSON value is damaged, so it is not used");
        T::default()
    }))
}
