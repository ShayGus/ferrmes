//! The start of the file, where `SQLite` writes what the file is.

use std::{
    collections::{HashMap, HashSet},
    fs::File,
    io, mem,
    os::{
        fd::{AsRawFd, RawFd},
        unix::fs::FileExt,
    },
    path::{Path, PathBuf},
    sync::{LazyLock, Mutex, MutexGuard, PoisonError},
};

use super::{
    FileId,
    live::{read_start, with_closed_file},
    own::own_files,
    resolved,
};

const MAGIC: &[u8; 16] = b"SQLite format 3\0";
pub(crate) const HEADER_LENGTH: usize = 100;
/// Where the number is that Hermes gives to each new file.
const FILE_NUMBER: usize = 68;

/// The databases that this program looks into while it has a connection to them. It opens each one time and leaves it open,
/// because a close would drop the locks of `SQLite`. Only [`release_open_files_in`] closes those that nobody else has open.
static OPEN: LazyLock<Mutex<OpenFiles>> = LazyLock::new(Mutex::default);

#[derive(Default)]
struct OpenFiles {
    files: HashMap<PathBuf, (File, FileId)>,
    /// These stay open until the end of the program: a connection can still have the file that was here before.
    kept: HashSet<RawFd>,
}

impl OpenFiles {
    fn keep(&mut self, file: File) {
        self.kept.insert(file.as_raw_fd());
        mem::forget(file);
    }
}

fn open_files() -> MutexGuard<'static, OpenFiles> {
    OPEN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Reads a part of a database that can be open. It gives fewer bytes at the end of the file.
pub(crate) fn read_open_file(path: &Path, start: u64, length: usize) -> io::Result<Vec<u8>> {
    let id = FileId::read(path)?;
    let mut open = open_files();
    if open.files.get(path).is_none_or(|(_, known)| *known != id) {
        let file = File::open(path)?;
        let id = match file.metadata() {
            Ok(metadata) => (&metadata).into(),
            Err(error) => {
                open.keep(file);
                return Err(error);
            }
        };
        if let Some((replaced, _)) = open.files.insert(path.to_owned(), (file, id)) {
            open.keep(replaced);
        }
    }
    let Some((file, _)) = open.files.get(path) else {
        return Err(io::ErrorKind::NotFound.into());
    };
    let mut bytes = vec![0; length];
    let mut read = 0;
    while read < length {
        let place = start + u64::try_from(read).map_err(io::Error::other)?;
        match file.read_at(&mut bytes[read..], place) {
            Ok(0) => break,
            Ok(count) => read += count,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
    bytes.truncate(read);
    Ok(bytes)
}

/// Closes the files in this folder that [`read_open_file`] keeps open, so that somebody can delete the folder.
///
/// A file stays open while other code of this program has it open too, because the close would drop the locks of that
/// code. `alone` gets the paths and does the work while nobody opens a store of them.
pub(crate) fn release_open_files_in(folder: &Path, alone: impl FnOnce(&[PathBuf], &dyn Fn())) {
    let is_inside = |path: &Path| resolved(path).starts_with(folder);
    let open = open_files();
    let files = open.files.iter().filter(|(path, _)| is_inside(path));
    let files: Vec<_> = files.map(|(path, (_, id))| (path.clone(), *id)).collect();
    drop(open);
    if files.is_empty() {
        return;
    }
    let paths: Vec<_> = files.iter().map(|(path, _)| resolved(path)).collect();
    alone(&paths, &|| {
        for (path, id) in &files {
            // A store can have the file under another name.
            with_closed_file(path, || {
                if !is_in_use_elsewhere(*id) {
                    let mut open = open_files();
                    if open.files.get(path).is_some_and(|(_, now)| now == id) {
                        open.files.remove(path);
                    }
                }
                Ok(())
            });
        }
    });
}

/// `true` also if nobody knows, because a close is not safe then.
fn is_in_use_elsewhere(id: FileId) -> bool {
    let open = open_files();
    let own = open.files.values().map(|(file, _)| file.as_raw_fd());
    let own: HashSet<_> = own.chain(open.kept.iter().copied()).collect();
    drop(open);
    own_files().is_none_or(|all| {
        all.iter()
            .any(|(file, other)| *other == id && !own.contains(file))
    })
}

/// The number of the file in its header, or nothing while it is only in the write-ahead log.
pub(crate) fn file_number(path: &Path) -> Option<u32> {
    let header = read_open_file(path, 0, HEADER_LENGTH).ok()?;
    Header::new(&header)?
        .number(FILE_NUMBER)
        .filter(|number| *number != 0)
}

/// The first bytes of a database.
pub(crate) struct Header<'a>(&'a [u8]);

impl<'a> Header<'a> {
    /// `None` if this is no database.
    pub(crate) fn new(bytes: &'a [u8]) -> Option<Self> {
        bytes.starts_with(MAGIC).then_some(Self(bytes))
    }

    pub(crate) fn number(&self, place: usize) -> Option<u32> {
        let bytes = self.0.get(place..)?.first_chunk()?;
        Some(u32::from_be_bytes(*bytes))
    }

    pub(crate) fn page_size(&self) -> Option<u32> {
        let bytes = self.0.get(16..)?.first_chunk()?;
        Some(match u16::from_be_bytes(*bytes) {
            1 => 65_536,
            size => size.into(),
        })
    }
}

/// What is wrong with the start of a file that is there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NoDatabase {
    /// The file is empty, or it starts with zeros only.
    Empty,
    /// The file starts with something else.
    Other,
}

impl NoDatabase {
    /// Looks at a file that this program does not have open. `None` also if nobody can read it.
    pub(crate) fn at(path: &Path) -> Option<Self> {
        let start = read_start(path, 100)?;
        if start.starts_with(b"SQLite format 3") {
            None
        } else if start.iter().all(|byte| *byte == 0) {
            Some(Self::Empty)
        } else {
            Some(Self::Other)
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use crate::testing::can_write_in_other_program;

    use super::{super::live::LiveConnection, *};

    #[test]
    fn the_start_of_a_file_says_if_it_is_a_database() -> io::Result<()> {
        let home = tempfile::tempdir()?;
        let path = home.path().join("state.db");
        assert_eq!(NoDatabase::at(&path), None);
        for (start, expected) in [
            (vec![], Some(NoDatabase::Empty)),
            (vec![0; 4096], Some(NoDatabase::Empty)),
            (b"SQLite format 3\0...".to_vec(), None),
            (b"SQLite format 4\0...".to_vec(), Some(NoDatabase::Other)),
            ([vec![0; 99], vec![1]].concat(), Some(NoDatabase::Other)),
            ([vec![0; 100], vec![1]].concat(), Some(NoDatabase::Empty)),
        ] {
            fs::write(&path, &start)?;
            assert_eq!(NoDatabase::at(&path), expected, "{start:?}");
        }
        Ok(())
    }

    #[test]
    fn a_file_in_the_place_of_an_open_one_is_read_too() -> io::Result<()> {
        let home = tempfile::tempdir()?;
        let path = home.path().join("state.db");
        fs::write(&path, "first")?;
        assert_eq!(read_open_file(&path, 1, 100)?, b"irst");
        let other = home.path().join("other");
        fs::write(&other, "second")?;
        fs::rename(&other, &path)?;
        assert_eq!(read_open_file(&path, 0, 3)?, b"sec");
        fs::remove_file(&path)?;
        assert!(read_open_file(&path, 0, 3).is_err());
        Ok(())
    }

    #[test]
    fn a_look_into_an_open_file_keeps_its_locks() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("state.db");
        let conn = LiveConnection::open(&path).unwrap();
        conn.execute_batch("CREATE TABLE a (b); PRAGMA application_id=7; BEGIN IMMEDIATE")
            .unwrap();
        assert!(!can_write_in_other_program(&path));
        for _ in 0..3 {
            assert_eq!(file_number(&path), Some(7));
        }
        assert!(!can_write_in_other_program(&path));
        conn.execute_batch("COMMIT; PRAGMA application_id=0")
            .unwrap();
        assert!(can_write_in_other_program(&path));
        assert_eq!(file_number(&path), None);
    }

    /// `SQLite` loses its locks on a file when any part of the program closes it, also a file that another one replaced.
    #[test]
    fn a_replaced_file_keeps_its_locks() {
        let home = tempfile::tempdir().unwrap();
        let [path, replaced] = ["state.db", "replaced.db"].map(|name| home.path().join(name));
        let conn = LiveConnection::open(&path).unwrap();
        conn.execute_batch("PRAGMA application_id=7; BEGIN IMMEDIATE")
            .unwrap();
        assert_eq!(file_number(&path), Some(7));
        fs::rename(&path, &replaced).unwrap();
        fs::write(&path, "new").unwrap();
        assert_eq!(read_open_file(&path, 0, 3).unwrap(), b"new");
        assert!(!can_write_in_other_program(&replaced));
        drop(conn);
        assert!(can_write_in_other_program(&replaced));
    }

    #[test]
    fn a_folder_gives_an_error() {
        let home = tempfile::tempdir().unwrap();
        assert!(read_open_file(home.path(), 0, 4).is_err());
    }

    #[test]
    fn a_header_has_numbers() {
        let mut bytes = [0; HEADER_LENGTH];
        assert!(Header::new(&bytes).is_none());
        bytes[..16].copy_from_slice(MAGIC);
        bytes[96..].copy_from_slice(&[1, 2, 3, 4]);
        for (size, expected) in [([16, 0], 4096), ([0, 1], 65_536)] {
            bytes[16..18].copy_from_slice(&size);
            let header = Header::new(&bytes).unwrap();
            assert_eq!(header.page_size(), Some(expected));
            assert_eq!(header.number(96), Some(0x0102_0304));
            assert_eq!(header.number(97), None);
        }
        assert_eq!(Header::new(&bytes[..17]).unwrap().page_size(), None);
    }
}
