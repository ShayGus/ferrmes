//! Reads that do not wait for the writes of this program.

use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    thread,
    time::Duration,
};

use ferrmes_types::{Session, SessionId};
use rusqlite::Connection;
use tracing::debug;

use crate::{
    DatabaseSettings, Store, StoreError, StoreOptions,
    error::is_disk_error,
    files::{FileId, folder_of, live::LiveConnection},
    hermes_format::{LOG, show_path},
    journal::apply_settings,
    schema,
    search_index::{self, SharedUsable},
    sessions,
};

use super::{
    health, last_open_error,
    open::LABEL,
    pool::{Budget, LongRead, WAIT_TO_READ},
    registry, test_run,
};

/// While another program moves its log into the file, a read can fail for some milliseconds.
pub(super) const RETRIES: usize = 3;
pub(super) const PAUSE: Duration = Duration::from_millis(50);

/// The reads of a `state.db`, without its writes.
#[derive(Debug)]
pub struct Reader {
    pub(super) source: Source,
}

#[derive(Debug)]
pub(super) enum Source {
    /// Takes one of the readers that all stores of the file share.
    Store {
        store: Store,
        /// Another wait for locks than the usual one.
        wait: Option<Duration>,
    },
    Alone {
        // The order counts: the place of a long read gets free after the close.
        alone: Alone,
        live: Option<LiveRead>,
    },
}

#[derive(Debug)]
pub(super) struct LiveRead {
    _place: LongRead,
    home: Option<PathBuf>,
}

/// A connection that nobody else uses. It cannot change the file.
#[derive(Debug)]
pub(super) struct Alone {
    pub(super) conn: LiveConnection,
    pub(super) path: PathBuf,
    pub(super) usable_index: SharedUsable,
    pub(super) settings: DatabaseSettings,
}

/// How to open a file only for reads.
#[derive(Clone, Copy, Debug, Default)]
pub struct ReadOptions {
    /// How long the open and each read wait for another program. The usual time is 5 seconds.
    pub wait: Option<Duration>,
    /// Refuse a file that does not have all tables and columns of this version, and say which one is missing. Only
    /// [`Store::open`] adds them.
    pub needs_all_parts: bool,
}

impl Store {
    /// Reads for another thread. While this store waits for another program, the reader still answers, if the file has a
    /// write-ahead log.
    ///
    /// The file stays open until the reader goes away too.
    ///
    /// # Errors
    ///
    /// If somebody closed the file, and it does not open again.
    pub fn reader(&self) -> Result<Reader, StoreError> {
        Ok(self.shared_reader(None, self.lease()?))
    }

    fn shared_reader(&self, wait: Option<Duration>, lease: Arc<super::Lease>) -> Reader {
        let store = Self {
            path: self.path.clone(),
            options: self.options.clone(),
            creator: self.creator,
            lease: Mutex::new(lease),
            provider: Arc::clone(&self.provider),
        };
        Reader {
            source: Source::Store { store, wait },
        }
    }

    /// The same as [`reader`](Self::reader), but each read waits for another program only so long.
    ///
    /// # Errors
    ///
    /// Those of [`reader`](Self::reader).
    pub fn reader_with_wait(&self, wait: Duration) -> Result<Reader, StoreError> {
        Ok(self.shared_reader(Some(wait), self.lease()?))
    }

    /// Reads for one long piece of work. It gets a connection of its own, so that the short reads of others keep theirs.
    /// If that is not safe, or if there are too many already, this is the same as [`reader`](Self::reader).
    ///
    /// # Errors
    ///
    /// Those of [`reader`](Self::reader).
    pub fn long_reader(&self) -> Result<Reader, StoreError> {
        let path = &self.path;
        // Without a log, a long read would stop all commits.
        if self.options.check_provider(path).is_ok()
            && registry::has_log(path, FileId::of(path), None)
            && let Some(mut place) = Budget::of(path).long_read()
            && let Some(alone) = self.open_long()
        {
            place.note_opened();
            return Ok(Reader {
                source: Source::Alone {
                    alone,
                    live: Some(LiveRead {
                        _place: place,
                        home: self.options.home.clone(),
                    }),
                },
            });
        }
        self.reader()
    }

    fn open_long(&self) -> Option<Alone> {
        let path = &self.path;
        let opened = Alone::open(path, &self.options.database, ReadOptions::default());
        let opened = opened.and_then(|alone| {
            // Somebody can put another file here during the open.
            let number = schema::application_id(&alone.conn)?;
            Ok(registry::has_log(path, FileId::of(path), Some(number)).then_some(alone))
        });
        let shown = show_path(path);
        match opened {
            Ok(Some(alone)) => Some(alone),
            Ok(None) => {
                debug!(
                    target: LOG,
                    "long-read handle for {shown} opened a file its writer does not hold, reading the shared store",
                );
                None
            }
            Err(error) => {
                super::release_on_full(&error, self.options.home.as_deref());
                debug!(
                    target: LOG,
                    "long-read handle for {shown} unavailable, reading the shared store: {}",
                    error.log_message(),
                );
                None
            }
        }
    }
}

impl Alone {
    /// Does not change the database, and does not make it. The check of all parts can save the list of the columns in the
    /// folder `cache`.
    fn open(
        path: &Path,
        settings: &DatabaseSettings,
        options: ReadOptions,
    ) -> Result<Self, StoreError> {
        test_run::check(path)?;
        let mut retries = 0..RETRIES;
        loop {
            match Self::try_open(path, settings, options) {
                Err(StoreError::Sqlite(error))
                    if is_disk_error(&error) && retries.next().is_some() =>
                {
                    thread::sleep(PAUSE);
                }
                opened => return opened,
            }
        }
    }

    fn try_open(
        path: &Path,
        settings: &DatabaseSettings,
        options: ReadOptions,
    ) -> Result<Self, StoreError> {
        let conn = LiveConnection::read_only(path)?;
        conn.busy_timeout(options.wait.unwrap_or(WAIT_TO_READ))?;
        apply_settings(&conn, LABEL, &settings.now())?;
        if options.needs_all_parts {
            schema::columns::check(&conn, folder_of(path))?;
        }
        let usable_index = search_index::check(&conn, path)?;
        Ok(Self {
            conn,
            path: path.to_owned(),
            usable_index: SharedUsable::new(usable_index),
            settings: settings.clone(),
        })
    }

    pub(super) fn read<T>(
        &self,
        mut work: impl FnMut(&Connection) -> Result<T, StoreError>,
    ) -> Result<T, StoreError> {
        with_retries(&self.path, || work(&self.conn))
    }
}

/// Does the work of a read again after an error that ends by itself.
pub(super) fn with_retries<T>(
    path: &Path,
    mut work: impl FnMut() -> Result<T, StoreError>,
) -> Result<T, StoreError> {
    let mut retries = 0..RETRIES;
    loop {
        match work() {
            Err(StoreError::Sqlite(error)) if is_disk_error(&error) && retries.next().is_some() => {
                thread::sleep(PAUSE);
            }
            result => return result.inspect_err(|error| health::note(path, error)),
        }
    }
}

impl Reader {
    /// Opens a file that must be there, only for reads. It makes no database, and it does not bring an older one up to
    /// date. With [`ReadOptions::needs_all_parts`], it can save the list of the columns in `cache/schema_columns.json`.
    ///
    /// # Errors
    ///
    /// If the file is missing or damaged, or if it lacks a part that `read` asks for.
    pub fn open(
        path: &Path,
        options: &StoreOptions,
        read: ReadOptions,
    ) -> Result<Self, StoreError> {
        options.check_provider(path)?;
        let opened = Alone::open(path, &options.database, read);
        // Who asks for all parts wants to know if the file is old, and shows the answer itself.
        let alone = opened.inspect_err(|error| {
            let is_note = !read.needs_all_parts && !matches!(error, StoreError::TestRun { .. });
            if is_note {
                last_open_error::note(error);
            }
        })?;
        Ok(Self {
            source: Source::Alone { alone, live: None },
        })
    }

    pub(crate) fn database_path(&self) -> &Path {
        match &self.source {
            Source::Store { store, .. } => store.path(),
            Source::Alone { alone, .. } => &alone.path,
        }
    }

    pub(crate) fn home(&self) -> Option<&Path> {
        match &self.source {
            Source::Store { store, .. } => store.options.home.as_deref(),
            Source::Alone { live, .. } => live.as_ref().and_then(|live| live.home.as_deref()),
        }
    }

    pub(crate) fn read<T>(
        &self,
        work: impl FnMut(&Connection) -> Result<T, StoreError>,
    ) -> Result<T, StoreError> {
        match &self.source {
            Source::Store { store, wait } => store.lease()?.holder.read(*wait, work),
            Source::Alone { alone, live } => watch_live(alone.read(work), live.as_ref()),
        }
    }

    /// The same as [`Store::read_once`].
    pub(crate) fn read_once<T>(
        &self,
        mut work: impl FnMut(&Connection) -> Result<T, StoreError>,
    ) -> Result<T, StoreError> {
        match &self.source {
            Source::Store { store, wait } => store.lease()?.holder.read_once(*wait, work),
            Source::Alone { alone, live } => watch_live(work(&alone.conn), live.as_ref()),
        }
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

pub(super) fn watch_live<T>(
    result: Result<T, StoreError>,
    live: Option<&LiveRead>,
) -> Result<T, StoreError> {
    result.inspect_err(|error| {
        if let Some(live) = live {
            super::release_on_full(error, live.home.as_deref());
        }
    })
}

#[cfg(test)]
mod tests {
    use std::{fs, time::Instant};

    use ferrmes_types::{NewSession, Source, UserMessage};
    use rusqlite::Connection;

    use super::*;
    use crate::{SqliteProblem, StorageProbe, StoreOptions};

    fn open(path: &Path, read: ReadOptions) -> Result<Reader, StoreError> {
        Reader::open(path, &StoreOptions::default(), read)
    }

    // DISK-002: a live read translates SQLITE_FULL, but an inspection of a different file does not free its reserve.
    #[test]
    fn disk_watchdog_only_a_live_read_releases_the_reserve() {
        use crate::disk_space::{RESERVE_NAME, Reserve};

        fn full() -> Result<(), StoreError> {
            let scratch = Connection::open_in_memory()?;
            scratch.execute_batch("CREATE TABLE pages (body BLOB); PRAGMA max_page_count=2;")?;
            scratch.execute("INSERT INTO pages VALUES (zeroblob(1048576))", [])?;
            Ok(())
        }

        let home = tempfile::tempdir().unwrap();
        let options = StoreOptions {
            home: Some(home.path().to_owned()),
            ..StoreOptions::default()
        };
        let store = Store::open(&home.path().join("state.db"), options.clone()).unwrap();
        let other = tempfile::tempdir().unwrap();
        let other_path = other.path().join("state.db");
        Store::open(&other_path, StoreOptions::default())
            .unwrap()
            .close()
            .unwrap();
        let inspection = Reader::open(&other_path, &options, ReadOptions::default()).unwrap();
        let shared = store.reader().unwrap();
        let long = store.long_reader().unwrap();
        assert!(matches!(
            long.source,
            super::Source::Alone { live: Some(_), .. }
        ));
        let reserve = home.path().join(RESERVE_NAME);
        for (reader, remains) in [(&inspection, true), (&shared, false), (&long, false)] {
            Reserve::at(home.path()).ensure(1);
            assert!(reserve.exists());
            let error = reader.read_once(|_| full()).unwrap_err();
            assert_eq!(error.sqlite_problem(), Some(SqliteProblem::DiskFull));
            assert_eq!(reserve.exists(), remains);
        }
    }

    const ALL_PARTS: ReadOptions = ReadOptions {
        wait: None,
        needs_all_parts: true,
    };

    /// A store with the chat `s`, without a log.
    fn stored(home: &Path) -> std::path::PathBuf {
        let path = home.join("state.db");
        let mut store = Store::open(&path, StoreOptions::default()).unwrap();
        let id = SessionId::new("s").unwrap();
        let session = NewSession::new(id.clone(), Source::new("cli").unwrap());
        store.create_session(&session).unwrap();
        let message = UserMessage::new("hello");
        store.append(&id, &message.into()).unwrap();
        store.close().unwrap();
        Store::close_all_in(home);
        let conn = Connection::open(&path).unwrap();
        conn.pragma_update(None, "journal_mode", "delete").unwrap();
        path
    }

    fn files(home: &Path) -> Vec<String> {
        let files = fs::read_dir(home).unwrap();
        let mut names: Vec<_> = files
            .map(|file| file.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    /// DBF-006 and DBF-004: `test_never_creates_a_missing_store` in `test_holder_lifecycle.py`, and
    /// `test_reader_is_read_only_owned_and_never_creates` in `test_assembly.py` of Hermes.
    #[test]
    fn a_reader_does_not_make_a_file() {
        let home = tempfile::tempdir().unwrap();
        for path in [
            home.path().join("state.db"),
            home.path().join("absent/state.db"),
        ] {
            assert_eq!(Store::probe(&path), StorageProbe::NotInitialized);
            let error = open(&path, ReadOptions::default()).unwrap_err();
            assert_eq!(error.sqlite_problem(), Some(SqliteProblem::CannotOpen));
            assert_eq!(error.to_string(), "unable to open database file");
        }
        assert_eq!(files(home.path()), [""; 0]);
    }

    /// DBF-006: `test_never_migrates_an_old_store` in `test_holder_lifecycle.py` of Hermes.
    #[test]
    fn a_reader_does_not_change_an_old_file() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("state.db");
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(
            "CREATE TABLE state_meta (key TEXT PRIMARY KEY, value TEXT);
             INSERT INTO state_meta VALUES ('who', 'old')",
        )
        .unwrap();
        drop(conn);
        let before = fs::read(&path).unwrap();

        let reader = open(&path, ReadOptions::default()).unwrap();
        let who = reader.read(|conn| Ok(schema::meta::get(conn, "who")?));
        assert_eq!(who.unwrap().as_deref(), Some("old"));
        let written = reader.read(|conn| Ok(schema::meta::set(conn, "who", "new")?));
        let error = written.unwrap_err();
        assert_eq!(error.to_string(), "attempt to write a readonly database");
        drop(reader);
        assert!(fs::read(&path).unwrap() == before);
        assert_eq!(files(home.path()), ["state.db"]);
    }

    /// UPG-010: `test_reader_check_drift.py` and `test_schema_read_probe.py` of Hermes.
    #[test]
    fn a_reader_can_refuse_a_file_that_lacks_a_part() {
        let home = tempfile::tempdir().unwrap();
        let path = stored(home.path());
        open(&path, ALL_PARTS).unwrap();
        for (change, missing) in [
            (
                "ALTER TABLE messages DROP COLUMN api_content",
                "no such column: messages.api_content",
            ),
            (
                "DROP TABLE gateway_routing",
                "no such table: gateway_routing",
            ),
        ] {
            Connection::open(&path)
                .unwrap()
                .execute_batch(change)
                .unwrap();
            let error = open(&path, ALL_PARTS).unwrap_err();
            assert!(matches!(error, StoreError::MissingParts(_)));
            assert_eq!(error.to_string(), missing);
            let id = SessionId::new("s").unwrap();
            let reader = open(&path, ReadOptions::default()).unwrap();
            assert!(reader.session(&id).unwrap().is_some());
        }
    }

    /// DBF-004: `test_an_unknown_provider_raises_at_first_use_and_at_ready` in `test_assembly.py` of Hermes.
    #[test]
    fn a_reader_refuses_a_provider_that_nobody_knows() {
        let home = tempfile::tempdir().unwrap();
        let options = StoreOptions {
            database: DatabaseSettings::from_config("persistence: {provider: bogus}", |text| text),
            ..StoreOptions::default()
        };
        let path = home.path().join("state.db");
        let error = Reader::open(&path, &options, ReadOptions::default()).unwrap_err();
        let text = error.to_string();
        assert!(
            text.contains("unknown persistence provider 'bogus'"),
            "{text}"
        );
        assert_eq!(files(home.path()), [""; 0]);
    }

    /// DAM-006: `test_readonly_fts_decode_error.py` of Hermes. The byte 0x81 is no text in UTF-8.
    #[test]
    fn a_reader_opens_a_file_with_broken_text() {
        let home = tempfile::tempdir().unwrap();
        let path = stored(home.path());
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(
            "UPDATE messages SET content = CAST(x'61625F816364' AS TEXT);
             INSERT INTO messages_fts(messages_fts) VALUES('rebuild')",
        )
        .unwrap();
        let reader = open(&path, ReadOptions::default()).unwrap();
        let id = SessionId::new("s").unwrap();
        assert!(reader.session(&id).unwrap().is_some());
    }

    /// LOCKF-006: `test_reader_patience.py` and `TestReadWithOwnTimeout` in `test_holder_lifecycle.py` of Hermes. The
    /// usual wait is 5 seconds, so a shorter time shows that the read has its own.
    #[test]
    fn a_read_waits_as_long_as_its_reader_says() {
        const WAIT: Duration = Duration::from_millis(400);
        fn assert_waits<T>(read: impl FnOnce() -> Result<T, StoreError>) {
            let start = Instant::now();
            let error = read().err().unwrap();
            assert_eq!(error.sqlite_problem(), Some(SqliteProblem::Busy));
            let waited = start.elapsed();
            assert!(waited >= WAIT * 7 / 10, "{waited:?}");
            assert!(waited < Duration::from_secs(3), "{waited:?}");
        }
        let home = tempfile::tempdir().unwrap();
        let path = stored(home.path());
        let id = SessionId::new("s").unwrap();
        let short = ReadOptions {
            wait: Some(WAIT),
            ..ReadOptions::default()
        };
        let reader = open(&path, short).unwrap();
        let options = StoreOptions {
            database: DatabaseSettings::from_config("database: {journal_mode: delete}", |text| {
                text
            }),
            ..StoreOptions::default()
        };
        let store = Store::open(&path, options).unwrap();
        let shared = store.reader_with_wait(WAIT).unwrap();

        let other = Connection::open(&path).unwrap();
        other.execute_batch("BEGIN EXCLUSIVE").unwrap();
        assert_waits(|| open(&path, short));
        assert_waits(|| reader.session(&id));
        assert_waits(|| shared.session(&id));
        other.execute_batch("ROLLBACK").unwrap();
        assert!(reader.session(&id).unwrap().is_some());
        assert!(shared.session(&id).unwrap().is_some());
        let wait: i64 = store
            .read(|conn| Ok(conn.pragma_query_value(None, "busy_timeout", |row| row.get(0))?))
            .unwrap();
        assert!(wait > 400, "{wait}");
    }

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

    /// The rules are those of `test_storage_health_latch.py`. For Hermes, damaged JSON is damage of the file too.
    #[test]
    fn a_read_of_damaged_json_stops_the_writes_of_each_store() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("state.db");
        let open = || Store::open_alone(&path, StoreOptions::default()).unwrap();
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
