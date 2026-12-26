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

/// A connection that the whole program knows, so that no other code of it opens and closes the file.
#[derive(Debug)]
pub(crate) struct LiveConnection {
    // The order counts: the entry goes away after the file is closed.
    conn: Connection,
    _entry: Option<Entry>,
}

impl LiveConnection {
    pub(crate) fn open(path: &Path) -> rusqlite::Result<Self> {
        let flags = OpenFlags::SQLITE_OPEN_READ_WRITE
            | OpenFlags::SQLITE_OPEN_CREATE
            | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        Self::with_flags(path, flags)
    }

    pub(crate) fn read_only(path: &Path) -> rusqlite::Result<Self> {
        Self::with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )
    }

    fn with_flags(path: &Path, flags: OpenFlags) -> rusqlite::Result<Self> {
        let entry = Entry::new(path);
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
    /// Hermes asks `SQLite` for the path and cannot read one with an unknown byte. It does not know such a connection.
    fn new(path: &Path) -> Option<Self> {
        let path = resolved(path);
        path.to_str()?;
        *live().entry(path.clone()).or_default() += 1;
        Some(Self(path))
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
    let path = resolved(path);
    let live = live();
    if is_live(&live, &path) {
        return None;
    }
    work().ok()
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
