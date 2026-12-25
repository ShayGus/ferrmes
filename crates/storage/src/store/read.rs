//! The reads.

use std::{path::Path, thread, time::Duration};

use rusqlite::Connection;

use crate::{Store, StoreError, error::is_disk_error};

use super::health;

/// How long a read waits for another program, as in Hermes.
const WAIT_TO_READ: Duration = Duration::from_secs(5);
const RETRIES: usize = 3;
const PAUSE: Duration = Duration::from_millis(50);

impl Store {
    /// Does work that only reads. The work can run more than one time.
    ///
    /// While another program moves its log into the file, a read can fail for some milliseconds. A new connection would
    /// drop the locks of this program, so the same one tries again.
    pub(crate) fn read<T>(
        &self,
        work: impl FnMut(&Connection) -> Result<T, StoreError>,
    ) -> Result<T, StoreError> {
        read(&self.conn, self.guard.path(), work)
    }
}

/// See [`Store::read`].
pub(super) fn read<T>(
    conn: &Connection,
    path: &Path,
    mut work: impl FnMut(&Connection) -> Result<T, StoreError>,
) -> Result<T, StoreError> {
    let previous = conn.pragma_query_value(None, "busy_timeout", |row| row.get::<_, u64>(0))?;
    conn.busy_timeout(WAIT_TO_READ)?;
    let mut retries = 0..RETRIES;
    let result = loop {
        match work(conn) {
            Err(StoreError::Sqlite(error)) if is_disk_error(&error) && retries.next().is_some() => {
                thread::sleep(PAUSE);
            }
            result => break result,
        }
    };
    let restored = conn.busy_timeout(Duration::from_millis(previous));
    let value = result.inspect_err(|error| health::note(path, error))?;
    restored?;
    Ok(value)
}

#[cfg(test)]
mod tests {
    use ferrmes_types::{NewSession, SessionId, Source};

    use super::*;
    use crate::{SqliteProblem, StoreOptions};

    /// The rules are those of `test_storage_health_latch.py`. For Hermes, damaged JSON is damage of the file too.
    #[test]
    fn a_read_of_damaged_json_stops_the_writes_of_each_store() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("state.db");
        let open = || Store::open(&path, StoreOptions::default()).unwrap();
        let (reader, mut writer) = (open(), open());
        let read = reader.read(|conn| {
            conn.query_one("SELECT json_extract('{', '$')", [], |_| Ok(()))?;
            Ok(())
        });
        let problem = read.unwrap_err().sqlite_problem();
        assert_eq!(problem, Some(SqliteProblem::Damaged));

        let id = SessionId::new("s").unwrap();
        let session = NewSession::new(id.clone(), Source::new("cli").unwrap());
        let written = writer.create_session(&session);
        assert!(matches!(written, Err(StoreError::Damaged(_))));
        assert!(writer.session(&id).unwrap().is_none());
    }
}
