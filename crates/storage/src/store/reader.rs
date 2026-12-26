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
    hermes_format::LOG,
    journal::apply_settings,
    schema, search_index, sessions,
};

use super::{
    health, last_open_error,
    open::LABEL,
    pool::{Budget, LongRead, WAIT_TO_READ},
    registry, test_run,
    turn::Site,
};

/// While another program moves its log into the file, a read can fail for some milliseconds.
pub(super) const RETRIES: usize = 3;
pub(super) const PAUSE: Duration = Duration::from_millis(50);

/// The reads of a `state.db`, without its writes.
#[derive(Debug)]
pub struct Reader {
    source: Source,
}

#[derive(Debug)]
enum Source {
    /// Takes one of the readers that all stores of the file share.
    Store {
        store: Store,
        /// Another wait for locks than the usual one.
        wait: Option<Duration>,
    },
    Alone {
        // The order counts: the place of a long read gets free after the close.
        alone: Alone,
        _place: Option<LongRead>,
    },
}

/// A connection that nobody else uses. It cannot change the file.
#[derive(Debug)]
struct Alone {
    conn: LiveConnection,
    path: PathBuf,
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
            lease: Mutex::new(lease),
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
        if registry::has_log(path, FileId::of(path), None)
            && let Some(mut place) = Budget::of(path).long_read()
            && let Some(alone) = self.open_long()
        {
            place.note_opened();
            return Ok(Reader {
                source: Source::Alone {
                    alone,
                    _place: Some(place),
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
        let shown = path.display();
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
                debug!(
                    target: LOG,
                    "long-read handle for {shown} unavailable, reading the shared store: {error}",
                );
                None
            }
        }
    }
}

impl Alone {
    /// Makes no file and no folder, and changes nothing.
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
        apply_settings(&conn, LABEL, settings)?;
        if options.needs_all_parts {
            schema::columns::check(&conn, folder_of(path))?;
        }
        search_index::check(&conn)?;
        Ok(Self {
            conn,
            path: path.to_owned(),
        })
    }

    fn read<T>(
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
    /// Opens a file that must be there, only for reads. It makes no file, and it does not bring an older file up to date.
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
            source: Source::Alone {
                alone,
                _place: None,
            },
        })
    }

    #[track_caller]
    pub(crate) fn read<T>(
        &self,
        work: impl FnMut(&Connection) -> Result<T, StoreError>,
    ) -> Result<T, StoreError> {
        match &self.source {
            Source::Store { store, wait } => store.lease()?.holder.read(*wait, Site::here(), work),
            Source::Alone { alone, .. } => alone.read(work),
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

#[cfg(test)]
mod tests {
    use ferrmes_types::{NewSession, Source};

    use super::*;
    use crate::{SqliteProblem, StoreOptions};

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
