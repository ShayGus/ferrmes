//! Where a search reads: in the readers that all stores of a file share, or in one that has a connection of its own.

use std::{path::Path, sync::Arc, time::Duration};

use rusqlite::Connection;
use tracing::warn;

use crate::{
    DatabaseSettings, MessageSearch, Reader, SearchHit, Store, StoreError,
    error::{is_index_damage, sqlite_message},
    hermes_format::LOG,
    search,
    search_index::{SharedUsable, Usable},
};

use super::{
    Lease, health,
    open::WAIT_TO_OPEN,
    patience::Patience,
    pool::SearchPermit,
    reader::{Alone, Source, watch_live},
};

#[cfg(test)]
mod reserve_tests;

/// One open file for all reads of a search.
pub(crate) struct SearchPlace<'a>(Place<'a>);

enum Place<'a> {
    Shared {
        lease: Arc<Lease>,
        wait: Option<Duration>,
    },
    Alone(&'a Alone),
}

impl Store {
    /// Finds messages by their text, the name of a tool or its input. A search does not wait for a write.
    ///
    /// # Errors
    ///
    /// If the file does not work, or if it has a value that Hermes cannot read either. A query with a wrong form finds
    /// nothing, and a damaged search index goes out of use.
    pub fn search_messages(&self, search: &MessageSearch) -> Result<Vec<SearchHit>, StoreError> {
        self.search_with_wait(search, None)
    }

    fn search_with_wait(
        &self,
        search: &MessageSearch,
        wait: Option<Duration>,
    ) -> Result<Vec<SearchHit>, StoreError> {
        let place = SearchPlace(Place::Shared {
            lease: self.lease()?,
            wait,
        });
        search::search_messages(&place, &self.options.database, search)
            .inspect_err(|error| super::release_on_full(error, self.options.home.as_deref()))
    }
}

impl Reader {
    /// The same as [`Store::search_messages`].
    ///
    /// # Errors
    ///
    /// Those of [`Store::search_messages`].
    pub fn search_messages(&self, search: &MessageSearch) -> Result<Vec<SearchHit>, StoreError> {
        match &self.source {
            Source::Store { store, wait } => store.search_with_wait(search, *wait),
            Source::Alone { alone, live } => {
                let settings: &DatabaseSettings = &alone.settings;
                let place = SearchPlace(Place::Alone(alone));
                watch_live(
                    search::search_messages(&place, settings, search),
                    live.as_ref(),
                )
            }
        }
    }
}

impl SearchPlace<'_> {
    /// See [`Store::read`].
    pub(crate) fn read<T>(
        &self,
        work: impl FnMut(&Connection) -> Result<T, StoreError>,
    ) -> Result<T, StoreError> {
        match &self.0 {
            Place::Shared { lease, wait } => lease.holder.read_untranslated(*wait, work),
            Place::Alone(alone) => alone.read(work),
        }
    }

    /// See [`Store::read_once`].
    pub(crate) fn read_once<T>(
        &self,
        mut work: impl FnMut(&Connection) -> Result<T, StoreError>,
    ) -> Result<T, StoreError> {
        match &self.0 {
            Place::Shared { lease, wait } => lease.holder.read_once_untranslated(*wait, work),
            Place::Alone(alone) => work(&alone.conn),
        }
    }

    /// Waits for the end of other searches. Without a reader of the pool, there is nothing to wait for.
    pub(crate) fn permit(&self) -> Option<SearchPermit<'_>> {
        match &self.0 {
            Place::Shared { lease, .. } if lease.holder.uses_log() => {
                Some(lease.holder.pool().budget().search_permit())
            }
            _ => None,
        }
    }

    pub(crate) fn usable_index(&self) -> &SharedUsable {
        match &self.0 {
            Place::Shared { lease, .. } => lease.holder.usable_index(),
            Place::Alone(alone) => &alone.usable_index,
        }
    }

    /// Goes on without the indexes if the error is about one of them. A store that only reads cannot say so in the file.
    pub(crate) fn leave_index(&self, error: &StoreError) -> Result<bool, StoreError> {
        let StoreError::Sqlite(reason) = error else {
            return Ok(false);
        };
        let alone = match &self.0 {
            Place::Shared { lease, .. } => {
                let patience = Patience::new(WAIT_TO_OPEN);
                return lease.holder.take_index_out_of_use(reason, patience);
            }
            Place::Alone(alone) => alone,
        };
        if !alone.usable_index.get().has_words() || !is_index_damage(reason) {
            return Ok(false);
        }
        warn!(
            target: LOG,
            "FTS search on a read-only handle hit index damage ({}); this handle answers from canonical rows. A writable \
             handle that hits it detaches the index for repair, or run `hermes sessions optimize-storage`.",
            sqlite_message(reason),
        );
        alone.usable_index.set(Usable::OutOfUse);
        Ok(true)
    }

    /// See [`health::note`].
    pub(crate) fn note(&self, error: &StoreError) {
        let path: &Path = match &self.0 {
            Place::Shared { lease, .. } => lease.holder.path(),
            Place::Alone(alone) => &alone.path,
        };
        health::note(path, error);
    }
}

#[cfg(test)]
mod tests {
    use std::{sync::mpsc, thread, time::Instant};

    use ferrmes_types::{NewSession, SessionId, UserMessage};

    use super::*;
    use crate::{
        ReadOptions, StorageProbe, StoreOptions, store,
        testing::{Log, is_alone},
    };

    const LONG: Duration = Duration::from_secs(60);

    fn stored(path: &Path, config: &str) -> Store {
        let options = StoreOptions {
            database: DatabaseSettings::from_config(config, |text| text),
            ..StoreOptions::default()
        };
        let mut store = Store::open(path, options).unwrap();
        let id = SessionId::new("s").unwrap();
        let source = ferrmes_types::Source::new("cli").unwrap();
        store
            .create_session(&NewSession::new(id.clone(), source))
            .unwrap();
        let message = UserMessage::new("the deploy is ready");
        store.append(&id, &message.into()).unwrap();
        store
    }

    fn place(store: &Store) -> SearchPlace<'_> {
        SearchPlace(Place::Shared {
            lease: store.lease().unwrap(),
            wait: None,
        })
    }

    fn count(found: Result<Vec<SearchHit>, StoreError>) -> usize {
        found.unwrap().len()
    }

    /// `test_search_admission.py` of Hermes: four searches at a time, so that other reads always find a reader. The line
    /// in the log has the wait beside the time of the search, and a search with an error gives its place back.
    #[test]
    fn the_fifth_search_waits_and_other_reads_do_not() {
        if !is_alone("store::search::tests::the_fifth_search_waits_and_other_reads_do_not") {
            return;
        }
        let log = Log::start();
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("state.db");
        let store = stored(&path, "sessions: {search_slow_ms: 0}");
        let search = MessageSearch::new("deploy");
        let note = "INSERT INTO state_meta (key, value) VALUES ('fts_rebuild_high_water', 'x')";
        store.with_conn(|conn| conn.execute_batch(note)).unwrap();
        for _ in 0..=4 {
            store.search_messages(&search).unwrap_err();
        }
        let note = "DELETE FROM state_meta WHERE key = 'fts_rebuild_high_water'";
        store.with_conn(|conn| conn.execute_batch(note)).unwrap();

        let place = place(&store);
        let mut permits: Vec<_> = (0..4).map(|_| place.permit().unwrap()).collect();
        let id = SessionId::new("s").unwrap();
        assert!(store.session(&id).unwrap().is_some());
        let only_reads =
            Reader::open(&path, &StoreOptions::default(), ReadOptions::default()).unwrap();
        assert_eq!(count(only_reads.search_messages(&search)), 1);

        let (sender, found) = mpsc::channel();
        let reader = store.reader().unwrap();
        let asked = Instant::now();
        let most = thread::scope(|scope| {
            scope.spawn(move || {
                sender.send(count(reader.search_messages(&search))).unwrap();
            });
            let early = found.recv_timeout(Duration::from_millis(300));
            assert_eq!(early, Err(mpsc::RecvTimeoutError::Timeout));
            let free = Instant::now();
            permits.pop();
            assert_eq!(found.recv_timeout(LONG), Ok(1));
            free.elapsed().as_millis()
        });
        let all = asked.elapsed().as_millis();
        let lines = log.lines();
        let line = lines.last().unwrap();
        let number = |name: &str| -> u128 {
            let (_, number) = line.split_once(name).unwrap();
            number.split_once("ms").unwrap().0.parse().unwrap()
        };
        // The log rounds to a whole number.
        assert!((1..=all + 1).contains(&number("admission_wait=")), "{line}");
        assert!(number("elapsed=") <= most + 1, "{line}");
    }

    /// `search_messages` in `search.py` of Hermes: "one log line per slow search", with its time in milliseconds.
    #[test]
    fn the_log_says_how_long_a_slow_search_took() {
        if !is_alone("store::search::tests::the_log_says_how_long_a_slow_search_took") {
            return;
        }
        let log = Log::start();
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("state.db");
        let config = "database: {journal_mode: delete}\nsessions: {search_slow_ms: 100}";
        let store = stored(&path, config);
        let slow = || -> Vec<String> {
            let lines = log.lines().into_iter();
            lines
                .filter(|line| line.contains("slow session search"))
                .collect()
        };
        let other = rusqlite::Connection::open(&path).unwrap();
        other.execute_batch("BEGIN EXCLUSIVE").unwrap();
        thread::scope(|scope| {
            let search = scope.spawn(|| store.search_messages(&MessageSearch::new("deploy")));
            thread::sleep(Duration::from_secs(1));
            drop(other);
            assert_eq!(count(search.join().unwrap()), 1);
        });
        let [line] = &slow()[..] else {
            panic!("{:?}", slow());
        };
        let (_, elapsed) = line.split_once("elapsed=").unwrap();
        let elapsed: u32 = elapsed.split_once("ms").unwrap().0.parse().unwrap();
        assert!(elapsed >= 100, "{line}");
    }

    /// `_search_admission` in `search.py` of Hermes: a store without a log has no readers of its own, so nobody waits for one.
    #[test]
    fn a_store_without_a_log_has_no_places_for_searches() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("state.db");
        let store = stored(&path, "database: {journal_mode: delete}");
        assert!(place(&store).permit().is_none());
        assert_eq!(
            count(store.search_messages(&MessageSearch::new("deploy"))),
            1
        );
        drop(store);
        store::Store::close_all_in(home.path());
    }

    /// `fts_rebuild_status` in `search.py` of Hermes: "so search never blocks on the writer".
    #[test]
    fn a_search_does_not_wait_for_a_write() {
        let home = tempfile::tempdir().unwrap();
        let store = stored(&home.path().join("state.db"), "");
        let reader = store.reader().unwrap();
        let (sender, found) = mpsc::channel();
        thread::scope(|scope| {
            store
                .with_conn(|conn| {
                    conn.execute_batch("BEGIN IMMEDIATE")?;
                    scope.spawn(move || {
                        let search = MessageSearch::new("deploy");
                        sender.send(count(reader.search_messages(&search))).unwrap();
                    });
                    assert_eq!(found.recv_timeout(LONG), Ok(1));
                    conn.execute_batch("ROLLBACK")
                })
                .unwrap();
        });
    }

    /// `test_an_inconclusive_rank_probe_keeps_the_corruption_closed` of Hermes: when the disk fails while the search looks for the reason of the damage,
    /// the file counts as damaged. The tests cannot make a disk fail, so this has only the last step.
    #[test]
    fn damage_that_a_search_cannot_explain_counts_for_the_file() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("state.db");
        let store = stored(&path, "");
        assert_eq!(Store::probe(&path), StorageProbe::Ready);
        let damage = rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CORRUPT);
        let damage = rusqlite::Error::SqliteFailure(damage, None);
        place(&store).note(&damage.into());
        assert_eq!(Store::probe(&path), StorageProbe::Corrupt);
    }
}
