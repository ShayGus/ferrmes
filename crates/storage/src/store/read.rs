//! The reads.

use std::{thread, time::Duration};

use rusqlite::Connection;

use crate::{Store, StoreError, journal::is_disk_error};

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
        mut work: impl FnMut(&Connection) -> Result<T, StoreError>,
    ) -> Result<T, StoreError> {
        self.conn.busy_timeout(WAIT_TO_READ)?;
        let mut retries = 0..RETRIES;
        loop {
            match work(&self.conn) {
                Err(StoreError::Sqlite(error))
                    if is_disk_error(&error) && retries.next().is_some() =>
                {
                    thread::sleep(PAUSE);
                }
                result => {
                    return result.inspect_err(|error| health::note(self.guard.path(), error));
                }
            }
        }
    }
}
