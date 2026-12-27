//! Drives the change of the search indexes to their present form.

use std::{
    thread,
    time::{Duration, Instant},
};

use rusqlite::Connection;
use tracing::{debug, info, warn};

use crate::{
    FileSize, Renewal, Store, StoreError, Unfinished,
    error::{is_operational, sqlite_message},
    hermes_format::{LOG, show_path},
    holders::foreign_holders,
    search_index::{
        INDEX_VERSION,
        renewal::{self, Leftover, RowsPerStep, Step},
    },
};

/// How often to look for other programs that have the file open.
const LOOK_AGAIN: Duration = Duration::from_secs(2);
const TRIES: u32 = 3;

impl Store {
    /// Whether the search indexes have an older form, or whether [`renew_search_index`](Self::renew_search_index) did not
    /// end.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn can_renew_search_index(&self) -> Result<bool, StoreError> {
        if !self.has_index()? {
            return Ok(false);
        }
        self.read_once(|conn| Ok(renewal::is_available(conn)?))
    }

    /// Gives the search indexes their present form. An older Hermes stored each message three times, and the present form
    /// needs much less space.
    ///
    /// In a large file this takes long, and then it needs free space for a second copy of the file. Other programs can
    /// use the file in between. After a stop or an error, call it again: it goes on where it stopped.
    ///
    /// # Errors
    ///
    /// If the file does not work, or if another program writes to it all the time.
    pub fn renew_search_index(&mut self, make_file_smaller: bool) -> Result<Renewal, StoreError> {
        let ended = |unfinished, file| Ok(Renewal { unfinished, file });
        if !self.has_index()? {
            return ended(Some(Unfinished::OutOfUse), FileSize::Same);
        }
        self.write(renewal::repair_notes)?;
        let must_put_aside = self.on_writer(renewal::must_put_aside)?;
        if must_put_aside {
            self.write(renewal::put_aside)?;
        }
        if must_put_aside || self.on_writer(renewal::can_lack_tables)? {
            self.with_writer(|writer| {
                renewal::make_tables(writer.conn)?;
                writer.state.index.note_new_tables();
                Ok(())
            })?;
        }

        self.drive(|store, rows| {
            let Some(last) = store.on_writer(renewal::last_message)? else {
                return Ok(Step::Done);
            };
            let step = store.write(|tx| renewal::add_messages(tx, last, rows))?;
            if step == Step::Done && store.on_writer(renewal::has_all_messages)? {
                store.write(renewal::finish_messages)?;
                info!(target: LOG, "Deferred FTS rebuild complete — all messages indexed.");
            }
            Ok(step)
        })?;
        let mut last_table = None;
        self.drive(|store, rows| {
            let Some(table) = store.read_once(|conn| Ok(renewal::next_old_table(conn)?))? else {
                return Ok(Step::Done);
            };
            if last_table.as_ref() != Some(&table) {
                store.read_once(|conn| renewal::check_place(conn, &table))?;
                last_table = Some(table);
                return Ok(Step::NewTable);
            }
            store.write(|tx| renewal::remove_old_rows(tx, &table, rows))?;
            Ok(Step::More)
        })?;
        let left = self.read_once(|conn| Ok(Leftover::find(conn)?))?;
        if let Some(unfinished) = left.unfinished() {
            let in_python = |is_true| if is_true { "True" } else { "False" };
            warn!(
                target: LOG,
                "FTS storage optimization did not settle ({}): pending={} trash={} empty_index={}",
                unfinished.name(),
                in_python(left.has_notes),
                in_python(left.has_old_tables),
                in_python(left.is_empty),
            );
            return ended(Some(unfinished), FileSize::Same);
        }

        let file = if !make_file_smaller {
            FileSize::Same
        } else if self.has_other_programs() {
            info!(
                target: LOG,
                "Skipping VACUUM after FTS optimize: another process is using {}",
                show_path(self.path()),
            );
            FileSize::InUse
        } else {
            self.make_file_smaller()?
        };
        let unfinished = self.write(|tx| Ok(renewal::settle(tx)?))?;
        if let Some(unfinished) = unfinished {
            warn!(target: LOG, "FTS storage optimization settle refused ({})", unfinished.name());
        } else {
            info!(target: LOG, "FTS storage optimization complete (layout v{INDEX_VERSION}).");
        }
        ended(unfinished, file)
    }

    /// Repeats a step until nothing is left. While another program has the file open, the steps are short, with pauses in
    /// between.
    fn drive(
        &mut self,
        mut step: impl FnMut(&mut Self, i64) -> Result<Step, StoreError>,
    ) -> Result<(), StoreError> {
        const SHORTEST_PAUSE: Duration = Duration::from_millis(200);
        const PAUSE_FACTOR: u32 = 4;

        let mut rows = RowsPerStep::start();
        let mut failures = 0;
        let mut last_look = Instant::now();
        let mut is_shared = self.has_other_programs();
        loop {
            let start = Instant::now();
            match step(self, rows.count()) {
                Ok(Step::Done) => return Ok(()),
                Ok(Step::NewTable) => rows = RowsPerStep::start(),
                Ok(Step::More) => {}
                Err(error) if can_pass(&error) && failures + 1 < TRIES => {
                    failures += 1;
                    warn!(target: LOG, "FTS optimize chunk failed (attempt {failures}, retrying): {error}");
                    thread::sleep(Duration::from_millis(250) * failures);
                    continue;
                }
                Err(error) => return Err(error),
            }
            failures = 0;
            let needed = start.elapsed();
            if last_look.elapsed() >= LOOK_AGAIN {
                is_shared = self.has_other_programs();
                last_look = Instant::now();
            }
            let wanted = if is_shared {
                RowsPerStep::SHARED
            } else {
                RowsPerStep::ALONE
            };
            rows.adapt(needed, wanted);
            if is_shared {
                thread::sleep(SHORTEST_PAUSE.max(needed * PAUSE_FACTOR));
            }
        }
    }

    fn has_other_programs(&self) -> bool {
        !foreign_holders(self.path(), self.options.home.as_deref()).is_empty()
    }

    fn has_index(&self) -> Result<bool, StoreError> {
        self.with_writer(|writer| Ok(writer.state.index.is_in_use()))
    }

    fn on_writer<T, E: Into<StoreError>>(
        &self,
        work: impl FnOnce(&Connection) -> Result<T, E>,
    ) -> Result<T, StoreError> {
        self.with_writer(|writer| work(writer.conn).map_err(Into::into))
    }

    /// `SQLite` writes the complete file again, without the empty pages.
    fn make_file_smaller(&self) -> Result<FileSize, StoreError> {
        self.on_writer(|conn| {
            let file = match conn.execute_batch("VACUUM") {
                Err(error) if is_operational(&error) => {
                    let error = sqlite_message(&error);
                    warn!(target: LOG, "VACUUM after FTS optimize failed: {error}");
                    FileSize::Failed
                }
                result => {
                    result?;
                    FileSize::Smaller
                }
            };
            if let Err(error) = super::open::copy_log(conn) {
                let error = sqlite_message(&error);
                debug!(target: LOG, "WAL checkpoint (PASSIVE) after optimize VACUUM failed: {error}");
            }
            Ok::<_, StoreError>(file)
        })
    }
}

/// Whether another try can work: another program can need the file for a moment. A damaged file stays damaged.
fn can_pass(error: &StoreError) -> bool {
    match error {
        StoreError::Locked | StoreError::WriteLocked { .. } => true,
        StoreError::Sqlite(error) => is_operational(error),
        _ => false,
    }
}

impl Unfinished {
    /// The name that Hermes has for it.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::OutOfUse => "fts5_unavailable",
            Self::Messages => "backfill_incomplete",
            Self::OldTables => "teardown_incomplete",
            Self::OldForm => "layout_drift",
        }
    }
}

#[cfg(test)]
mod tests {
    use rusqlite::ffi;

    use crate::StoreOptions;
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    use crate::testing::open_in_other_program;

    use super::*;

    struct Driven {
        end: Result<(), StoreError>,
        /// The wanted number of rows for each step.
        rows: Vec<i64>,
        time: Duration,
    }

    fn drive(steps: Vec<Result<Step, StoreError>>) -> Driven {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("state.db");
        let mut store = Store::open_alone(&path, StoreOptions::default()).unwrap();
        let mut steps = steps.into_iter();
        let mut rows = Vec::new();
        let start = Instant::now();
        let end = store.drive(|_, count| {
            rows.push(count);
            steps.next().unwrap()
        });
        let time = start.elapsed();
        assert_eq!(steps.count(), 0);
        Driven { end, rows, time }
    }

    #[test]
    fn a_step_gets_three_tries() {
        // A write waits itself for another program, and this is the error when it gives up.
        let waited = Duration::from_secs(1);
        let locked = || Err(StoreError::WriteLocked { waited });
        let failed = |code| {
            let error = rusqlite::Error::SqliteFailure(ffi::Error::new(code), None);
            Err(StoreError::Sqlite(error))
        };
        let two_times = drive(vec![
            locked(),
            failed(ffi::SQLITE_IOERR),
            Ok(Step::More),
            locked(),
            locked(),
            Ok(Step::Done),
        ]);
        two_times.end.unwrap();
        let three_times = drive(vec![locked(), locked(), locked()]);
        assert!(three_times.time >= Duration::from_millis(250 + 500));
        assert!(matches!(
            three_times.end,
            Err(StoreError::WriteLocked { .. })
        ));
        for damage in [failed(ffi::SQLITE_CORRUPT), Err(StoreError::InvalidInteger)] {
            drive(vec![damage]).end.unwrap_err();
        }
    }

    /// The log goes into the file, but it does not get empty: a program that writes at this moment would lose its place.
    #[test]
    fn a_smaller_file_has_its_new_size_at_once() -> Result<(), Box<dyn std::error::Error>> {
        let home = tempfile::tempdir()?;
        let path = home.path().join("state.db");
        let store = Store::open_alone(&path, StoreOptions::default())?;
        store.with_conn(|conn| {
            conn.execute_batch(
                "CREATE TABLE large (content); INSERT INTO large VALUES (zeroblob(1000000));
                 PRAGMA wal_checkpoint(PASSIVE)",
            )
        })?;
        let size = || path.metadata().map(|file| file.len());
        let before = size()?;
        store.with_conn(|conn| conn.execute_batch("DROP TABLE large"))?;
        assert_eq!(store.make_file_smaller()?, FileSize::Smaller);
        assert!(size()? + 900_000 < before);
        assert_ne!(home.path().join("state.db-wal").metadata()?.len(), 0);
        Ok(())
    }

    #[test]
    fn a_smaller_file_needs_the_file_for_a_moment() -> Result<(), Box<dyn std::error::Error>> {
        let home = tempfile::tempdir()?;
        let path = home.path().join("state.db");
        let store = Store::open_alone(&path, StoreOptions::default())?;
        let other = rusqlite::Connection::open(&path)?;
        other.execute_batch("BEGIN IMMEDIATE")?;
        assert_eq!(store.make_file_smaller()?, FileSize::Failed);
        other.execute_batch("COMMIT")?;
        assert_eq!(store.make_file_smaller()?, FileSize::Smaller);
        // Damage is no problem of the moment.
        other.execute_batch(
            "PRAGMA writable_schema = ON; UPDATE sqlite_schema SET sql = 'damage' WHERE name = 'idx_sessions_source';
             PRAGMA schema_version = 1000",
        )?;
        let end = store.make_file_smaller();
        assert!(matches!(end, Err(StoreError::Sqlite(_))), "{end:?}");
        Ok(())
    }

    /// As in `test_writer_that_opens_the_store_mid_run_gets_the_paced_cycle` of Hermes.
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    #[test]
    fn a_program_that_comes_later_makes_the_steps_short() {
        const STEP: Duration = Duration::from_millis(100);
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("state.db");
        let mut store = Store::open_alone(&path, StoreOptions::default()).unwrap();
        let mut other = None;
        let mut rows = Vec::new();
        let start = Instant::now();
        let end = store.drive(|_, count| {
            assert!(start.elapsed() < LOOK_AGAIN * 10, "{rows:?}");
            rows.push(count);
            if other.is_none() {
                other = open_in_other_program(&path, "SELECT 1");
                return Ok(Step::NewTable);
            }
            thread::sleep(STEP);
            Ok(match rows[1..] {
                [.., before, now] if now < before => Step::Done,
                _ => Step::More,
            })
        });
        end.unwrap();
        assert!(start.elapsed() >= LOOK_AGAIN, "{rows:?}");
        let mut other = other.unwrap();
        drop(other.stdin.take());
        assert!(other.wait().unwrap().success());
    }

    #[test]
    fn each_table_starts_with_a_small_step() {
        let steps = [
            Step::More,
            Step::More,
            Step::More,
            Step::NewTable,
            Step::More,
            Step::Done,
        ];
        let Driven { end, rows, .. } = drive(steps.map(Ok).into());
        end.unwrap();
        let start = RowsPerStep::start().count();
        assert_eq!(rows[0], start);
        assert_ne!(rows[1], start);
        // The number changes from the first one again, and at most by the factor two.
        assert!(rows[4] <= 2 * start, "{rows:?}");
    }
}
