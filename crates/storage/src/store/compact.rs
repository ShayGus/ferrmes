//! Makes a file smaller after many chats went away.

use tracing::{debug, warn};

use crate::{
    Store, StoreError,
    error::sqlite_message,
    hermes_format::LOG,
    search_index::{SUBSTRINGS, WORDS, probe},
};

use super::holder::Writer;

impl Store {
    /// Joins all parts of the search indexes, and writes the complete file again without its empty pages. Returns the
    /// number of indexes. No other program may use the file, because it would wait for a long time.
    ///
    /// # Errors
    ///
    /// If the file is damaged, or if there is no space for a second copy of it.
    pub fn compact(&mut self) -> Result<usize, StoreError> {
        self.with_writer(|Writer { conn, state }| {
            state.guard.check(Some(conn))?;
            let mut joined = 0;
            for table in [WORDS, SUBSTRINGS] {
                if !state.index.is_in_use() || probe(conn, table).is_err() {
                    continue;
                }
                match conn.execute(
                    &format!("INSERT INTO {table}({table}) VALUES('optimize')"),
                    [],
                ) {
                    Ok(_) => joined += 1,
                    Err(error) => {
                        let error = sqlite_message(&error);
                        warn!(target: LOG, "FTS optimize failed for {table}: {error}");
                    }
                }
            }
            let copy_log = |mode, moment| {
                let copied =
                    conn.query_row(&format!("PRAGMA wal_checkpoint({mode})"), [], |_| Ok(()));
                if let Err(error) = copied {
                    let error = sqlite_message(&error);
                    debug!(target: LOG, "WAL checkpoint ({mode}) {moment} VACUUM failed: {error}");
                }
            };
            copy_log("PASSIVE", "before");
            conn.execute_batch("VACUUM")?;
            // The new file is in the log, and the log would stay as large as the file.
            copy_log("TRUNCATE", "after");
            Ok(joined)
        })
    }

    /// The size of the file when the complete log is in it. `None` if nobody can read it.
    #[must_use]
    pub fn logical_size(&self) -> Option<u64> {
        let size = self.read_once(|conn| {
            let number =
                |name| conn.query_row(&format!("PRAGMA {name}"), [], |row| row.get::<_, i64>(0));
            Ok(number("page_count")?.unsigned_abs() * number("page_size")?.unsigned_abs())
        });
        size.inspect_err(
            |error| debug!(target: LOG, "Could not read logical DB size: {}", error.log_message()),
        )
        .ok()
    }
}
