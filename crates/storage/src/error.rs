use std::{io, path::PathBuf};

use ferrmes_types::SessionId;
use rusqlite::ErrorCode;

/// Why the database did not do its work. After an error of a write, the file is as it was before.
#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("cannot use {path}", path = .path.display())]
    File { path: PathBuf, source: io::Error },
    #[error(
        "state.db has the older form {0}. Start Hermes v1.0.8 one time with this home, and it changes the file"
    )]
    TooOld(i64),
    #[error("there is no chat `{0}`")]
    NoSession(SessionId),
    #[error("the chat `{0}` was deleted, and a deleted chat does not come back")]
    Retired(SessionId),
    #[error("the chat `{0}` ended when Hermes made it shorter. It goes on in a new chat")]
    ClosedByCompression(SessionId),
    #[error("the scalar content integer is outside SQLite’s signed 64-bit range")]
    ContentIntegerOutOfRange,
    #[error("a message needs the name of a role")]
    NoRole,
    #[error(
        "another program writes to state.db, and it did not finish in time. The file is not damaged"
    )]
    Locked,
    #[error("state.db does not work")]
    Sqlite(#[source] rusqlite::Error),
    #[error("cannot write a value as JSON")]
    Json(#[from] serde_json::Error),
}

impl From<rusqlite::Error> for StoreError {
    fn from(error: rusqlite::Error) -> Self {
        match error.sqlite_error_code() {
            Some(ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked) => Self::Locked,
            _ => Self::Sqlite(error),
        }
    }
}
