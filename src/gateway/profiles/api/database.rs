//! What the small databases of the HTTP interface share.

use std::{path::Path, time::Duration};

use rusqlite::{Connection, OpenFlags};
use serde_json::{Value, json};

use crate::gateway::{
    profiles::http::Made,
    rules::{Answer, HermesError, values::Plain},
};

/// Why a database did not do its work. Then nothing of it was saved.
#[derive(Debug, thiserror::Error)]
pub(super) enum Problem {
    #[error("the database does not answer")]
    Database(#[from] rusqlite::Error),
    #[error("a value is no JSON")]
    Json(#[from] serde_json::Error),
    #[error("only Python can hold a value")]
    OnlyPython,
    #[error(transparent)]
    Hermes(#[from] HermesError),
}

impl Problem {
    /// The end of a function. Python does the work again after a problem with the database, and shows it as before.
    pub(super) fn answer(self) -> Option<Answer> {
        match self {
            Self::Hermes(error) => Some(Answer::raises(error)),
            Self::Database(error) => {
                tracing::debug!("A database of the API server did not answer: {error}");
                None
            }
            Self::Json(_) | Self::OnlyPython => None,
        }
    }
}

/// Opens a database that is there. It waits for another program that writes.
pub(super) fn open(path: &Path, wait: Duration) -> rusqlite::Result<Connection> {
    let base = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
    base.busy_timeout(wait)?;
    Ok(base)
}

/// The value of a saved JSON text. Python reads it, so nothing in it gets lost on the way.
pub(super) fn loaded(text: &str) -> Value {
    json!(Made::by("json:loads", [text], json!({})))
}

/// The value as JSON has it. There, a tuple is a list. `None` is a value that only Python can write.
pub(super) fn without_tuples(value: Value) -> Option<Value> {
    fn lists(value: Value) -> Value {
        match value {
            Value::Array(items) => items.into_iter().map(lists).collect(),
            Value::Object(mut fields) => match fields.remove("$tuple") {
                Some(items) => lists(items),
                None => fields
                    .into_iter()
                    .map(|(name, value)| (name, lists(value)))
                    .collect(),
            },
            other => other,
        }
    }
    let Plain(value) = serde_json::from_value(lists(value)).ok()?;
    Some(value)
}
