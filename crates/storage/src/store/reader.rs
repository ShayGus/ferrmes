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

    /// Finds the chat with this name, or the chat whose name starts with `start`, if there is only one. As in Hermes,
    /// capital letters make no difference for the start.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn session_id_from(&self, start: &str) -> Result<Option<SessionId>, StoreError> {
        let ids: Vec<String> = self.read(|conn| {
            let mut query = conn.prepare_cached(
                "SELECT id FROM sessions WHERE lower(substr(id, 1, length(?1))) = lower(?1)
                 ORDER BY id = ?1 DESC LIMIT 2",
            )?;
            let ids = query.query_map([start], |row| row.get(0))?;
            Ok(ids.collect::<rusqlite::Result<_>>()?)
        })?;
        let is_clear = ids.len() == 1 || ids.first().is_some_and(|id| id == start);
        let id = ids.into_iter().next().filter(|_| is_clear);
        Ok(id.and_then(|id| SessionId::new(id).ok()))
    }
}

#[cfg(test)]
mod tests {
    use ferrmes_types::{NewSession, Source};

    use super::*;
    use crate::StoreOptions;

    /// The answers are those of `resolve_session_id` of Hermes.
    #[test]
    fn a_chat_is_found_by_the_start_of_its_name() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("state.db");
        let mut store = Store::open(&path, StoreOptions::default()).unwrap();
        for id in ["ab", "abc", "ABD", "x_1", "xy1"] {
            let id = SessionId::new(id).unwrap();
            let session = NewSession::new(id, Source::new("cli").unwrap());
            store.create_session(&session).unwrap();
        }
        let reader = store.reader().unwrap();
        for (start, id) in [
            ("ab", Some("ab")),
            ("abc", Some("abc")),
            ("abd", Some("ABD")),
            ("a", None),
            ("x_", Some("x_1")),
            ("x%", None),
            ("abcd", None),
        ] {
            let found = reader.session_id_from(start).unwrap();
            assert_eq!(found.as_ref().map(SessionId::as_str), id, "{start}");
        }
    }
}
