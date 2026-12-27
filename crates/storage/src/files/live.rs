//! The connections that this program has, and the reads of a database file without `SQLite`.

use std::{
    collections::HashMap,
    ffi::OsStr,
    fs::File,
    io::{self, Read},
    ops::{Deref, DerefMut},
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
    sync::{LazyLock, Mutex, MutexGuard, PoisonError},
};

use rusqlite::{Connection, OpenFlags};

use super::{LOG, SHARED_MEMORY, resolved};

/// How many connections this program has to each file. The paths have no links.
static LIVE: LazyLock<Mutex<HashMap<PathBuf, usize>>> = LazyLock::new(Mutex::default);

/// While somebody has the list, nobody can open a connection.
fn live() -> MutexGuard<'static, HashMap<PathBuf, usize>> {
    LIVE.lock().unwrap_or_else(PoisonError::into_inner)
}

const READ_WRITE: OpenFlags = OpenFlags::SQLITE_OPEN_READ_WRITE
    .union(OpenFlags::SQLITE_OPEN_CREATE)
    .union(OpenFlags::SQLITE_OPEN_NO_MUTEX);

/// A connection that the whole program knows, so that no other code of it opens and closes the file.
#[derive(Debug)]
pub(crate) struct LiveConnection {
    // The order counts: the entry goes away after the file is closed.
    conn: Connection,
    _entry: Option<Entry>,
}

impl LiveConnection {
    pub(crate) fn open(path: &Path) -> rusqlite::Result<Self> {
        Self::with_flags(path, READ_WRITE, Some(Entry::new(resolved(path))))
    }

    /// The connection of the store. Hermes asks `SQLite` for the path of this one, and cannot read one with an unknown
    /// byte. So it does not know such a connection. For all others it takes the path that it already has.
    pub(crate) fn open_store(path: &Path) -> rusqlite::Result<Self> {
        if resolved(path).to_str().is_some() {
            return Self::open(path);
        }
        Self::with_flags(path, READ_WRITE, None)
    }

    pub(crate) fn read_only(path: &Path) -> rusqlite::Result<Self> {
        Self::with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
            Some(Entry::new(resolved(path))),
        )
    }

    fn with_flags(path: &Path, flags: OpenFlags, entry: Option<Entry>) -> rusqlite::Result<Self> {
        Ok(Self {
            conn: Connection::open_with_flags(path, flags)?,
            _entry: entry,
        })
    }
}

impl Deref for LiveConnection {
    type Target = Connection;

    fn deref(&self) -> &Connection {
        &self.conn
    }
}

impl DerefMut for LiveConnection {
    fn deref_mut(&mut self) -> &mut Connection {
        &mut self.conn
    }
}

#[derive(Debug)]
struct Entry(PathBuf);

impl Entry {
    fn new(path: PathBuf) -> Self {
        *live().entry(path.clone()).or_default() += 1;
        Self(path)
    }
}

impl Drop for Entry {
    fn drop(&mut self) {
        let mut live = live();
        if let Some(count) = live.get_mut(&self.0) {
            *count -= 1;
            if *count == 0 {
                live.remove(&self.0);
            }
        }
    }
}

pub(crate) fn has_connection(path: &Path) -> bool {
    is_live(&live(), &resolved(path))
}

fn is_live(entries: &HashMap<PathBuf, usize>, path: &Path) -> bool {
    entries.contains_key(path)
        || [LOG, SHARED_MEMORY].iter().any(|suffix| {
            path.as_os_str()
                .as_bytes()
                .strip_suffix(suffix.as_bytes())
                .is_some_and(|main| entries.contains_key(Path::new(OsStr::from_bytes(main))))
        })
}

/// Does work that opens and closes the file. Gives nothing if the program has a connection to it, or if the work fails.
pub(crate) fn with_closed_file<T>(path: &Path, work: impl FnOnce() -> io::Result<T>) -> Option<T> {
    try_with_closed_file(path, work)?.ok()
}

/// `None` means a connection is live; a failed operation keeps its I/O error.
pub(crate) fn try_with_closed_file<T>(
    path: &Path,
    work: impl FnOnce() -> io::Result<T>,
) -> Option<io::Result<T>> {
    let path = resolved(path);
    let live = live();
    if is_live(&live, &path) {
        return None;
    }
    Some(work())
}

/// The first bytes of a file. A pipe or a device could stop the program, so only a normal file is read.
pub(crate) fn read_start(path: &Path, length: u64) -> Option<Vec<u8>> {
    if !path.is_file() {
        return None;
    }
    with_closed_file(path, || {
        let mut start = Vec::new();
        File::open(path)?.take(length).read_to_end(&mut start)?;
        Ok(start)
    })
}

#[cfg(test)]
mod tests {
    use std::{
        fs,
        os::unix::fs::symlink,
        sync::mpsc,
        thread,
        time::{Duration, Instant},
    };

    use super::*;

    #[test]
    fn a_file_with_a_connection_is_not_opened_beside_it() -> Result<(), Box<dyn std::error::Error>>
    {
        let home = tempfile::tempdir()?;
        let path = home.path().join("state.db");
        let link = home.path().join("link.db");
        fs::write(&path, "")?;
        symlink(&path, &link)?;
        assert_eq!(read_start(&link, 16), Some(Vec::new()));
        let first = LiveConnection::open(&link)?;
        let second = LiveConnection::open(&path)?;
        drop(first);
        assert!(has_connection(&path) && has_connection(&link));
        assert_eq!(read_start(&path, 16), None);
        for suffix in [LOG, SHARED_MEMORY] {
            let side = super::super::beside(&path, suffix);
            let alias = super::super::beside(&link, suffix);
            fs::write(&side, "live")?;
            symlink(&side, &alias)?;
            for file in [&side, &alias] {
                assert!(has_connection(file));
                assert_eq!(read_start(file, 16), None);
            }
        }
        drop(second);
        assert!(!has_connection(&path));
        assert_eq!(read_start(&path, 16), Some(Vec::new()));
        assert_eq!(read_start(home.path(), 16), None);
        Ok(())
    }

    /// `connect_tracked` of Hermes: with a `tracking_path` it takes that one, and without it asks `SQLite`.
    #[cfg(target_os = "linux")]
    #[test]
    fn only_the_store_is_unknown_when_its_path_has_an_unknown_byte() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join(OsStr::from_bytes(b"caf\xff.db"));
        let store = LiveConnection::open_store(&path).unwrap();
        assert!(!has_connection(&path));
        for other in [LiveConnection::open, LiveConnection::read_only] {
            let other = other(&path).unwrap();
            assert!(has_connection(&path));
            drop(other);
            assert!(!has_connection(&path));
        }
        drop(store);
        let path = home.path().join("state.db");
        let _store = LiveConnection::open_store(&path).unwrap();
        assert!(has_connection(&path));
    }

    #[test]
    fn nobody_opens_the_file_while_somebody_reads_it() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("state.db");
        fs::write(&path, "").unwrap();
        let (send, receive) = mpsc::channel();
        thread::scope(|scope| {
            let opened = with_closed_file(&path, || {
                scope.spawn(|| send.send(LiveConnection::open(&path).is_ok()).unwrap());
                Ok(receive.recv_timeout(Duration::from_millis(200)))
            });
            assert_eq!(opened, Some(Err(mpsc::RecvTimeoutError::Timeout)));
            assert_eq!(receive.recv(), Ok(true));
        });
    }

    #[test]
    fn a_new_connection_does_not_look_into_the_file() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("state.db");
        let other = Connection::open(&path).unwrap();
        other
            .execute_batch(
                "CREATE TABLE a (b); PRAGMA writable_schema=ON;
                 INSERT INTO sqlite_master SELECT * FROM sqlite_master; BEGIN EXCLUSIVE",
            )
            .unwrap();
        let start = Instant::now();
        let conn = LiveConnection::open(&path).unwrap();
        // A look would wait for the lock, and `rusqlite` gives up after five seconds.
        assert!(start.elapsed() < Duration::from_secs(5));
        drop(other);
        assert!(conn.execute_batch("SELECT 1 FROM a").is_err());
    }
}
