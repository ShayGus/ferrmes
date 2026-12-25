//! Reads that do not wait for the writes of this program.

use std::path::PathBuf;

use ferrmes_types::{Session, SessionId};
use rusqlite::Connection;

use crate::{Store, StoreError, files::live::LiveConnection, sessions};

use super::read;

/// A second look at the file of a [`Store`], for a program with more than one thread. While the store waits for another
/// program, the reader still answers, if the file has a write-ahead log.
///
/// Close it before the store.
#[derive(Debug)]
pub struct Reader {
    conn: LiveConnection,
    path: PathBuf,
}

impl Store {
    /// # Errors
    ///
    /// If the file does not open.
    pub fn reader(&self) -> Result<Reader, StoreError> {
        let path = self.path().to_owned();
        let conn = LiveConnection::open_to_read(&path)?;
        Ok(Reader { conn, path })
    }
}

impl Reader {
    pub(crate) fn read<T>(
        &self,
        work: impl FnMut(&Connection) -> Result<T, StoreError>,
    ) -> Result<T, StoreError> {
        read::read(&self.conn, &self.path, work)
    }

    /// The same as [`Store::session`].
    ///
    /// # Errors
    ///
    /// Those of [`Store::session`].
    pub fn session(&self, id: &SessionId) -> Result<Option<Session>, StoreError> {
        self.read(|conn| sessions::session(conn, id))
    }

    /// Finds the chat whose name starts with `start`, if there is only one.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn session_id_from(&self, start: &str) -> Result<Option<SessionId>, StoreError> {
        let ids: Vec<String> = self.read(|conn| {
            // The function compares capital letters too. The names of the gateway have none.
            let mut query = conn.prepare_cached(
                "SELECT id FROM sessions WHERE substr(id, 1, length(?1)) = ?1 LIMIT 2",
            )?;
            let ids = query.query_map([start], |row| row.get(0))?;
            Ok(ids.collect::<rusqlite::Result<_>>()?)
        })?;
        match <[String; 1]>::try_from(ids) {
            Ok([id]) => Ok(SessionId::new(id).ok()),
            Err(_) => Ok(None),
        }
    }
}
