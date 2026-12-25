//! Saves a write-ahead log that somebody deleted while this program had it open.
//!
//! The deleted log can have messages that are nowhere else, and the system throws it away when this program ends. So it
//! goes into a new folder beside the database, together with the database as it is now. Nobody puts the two together
//! here, because the owner must decide that.

use std::{
    fs::{self, File},
    io::{self, Write},
    os::unix::fs::FileExt,
    path::{Path, PathBuf},
    process,
};

use chrono::{DateTime, Utc};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::hermes_format::os_error;

use super::{
    FileId, LOG, SHARED_MEMORY, SideFiles, beside, folder_of,
    header::{HEADER_LENGTH, Header, read_open_file},
};

/// A larger database stays where it is. It does not go away with this program, and a copy could take very long.
const LARGEST_COPY: u64 = 512 * 1024 * 1024;
const CHUNK: usize = 8 * 1024 * 1024;

/// When the program saw that the log is gone.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Moment {
    Write,
    Close,
}

impl Moment {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Write => "halt",
            Self::Close => "close",
        }
    }
}

/// Saves the log with the numbers in `lost`, and returns the new folder. An error says why, and then nothing changed.
pub(crate) fn save(path: &Path, lost: SideFiles, moment: Moment) -> Result<PathBuf, String> {
    let shown = path.display();
    let Some(log) = lost.log else {
        return Err(format!(
            "no recorded WAL generation identity for {shown}; refusing to guess it by pathname"
        ));
    };
    let missing = || {
        format!(
            "this process no longer holds the retired WAL inode ({}, {}) of {shown}",
            log.device, log.inode
        )
    };
    let open_log = open_log(log)
        .map_err(|error| {
            format!(
                "cannot open the retired WAL of {shown}: {}",
                os_error(&error, &[])
            )
        })?
        .ok_or_else(missing)?;
    let metadata = open_log.metadata().map_err(|error| {
        let error = os_error(&error, &[]);
        format!("cannot stat the retired WAL of {shown}: {error}")
    })?;

    if FileId::from(&metadata) != log {
        return Err(missing());
    }
    let log_size = metadata.len();
    let (folder, unfinished) = reserve(path, Utc::now())?;
    let saved = (|| {
        let rescue = Rescue {
            path,
            name: path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into(),
            folder: &unfinished,
        };
        rescue.save(lost, (log, &open_log, log_size), moment)?;
        sync(&unfinished)?;
        fs::rename(&unfinished, &folder).map_err(Fault::of(&[&unfinished, &folder]))
    })()
    .inspect_err(|_| {
        fs::remove_dir_all(&unfinished).ok();
    })
    .and_then(|()| sync(folder_of(&folder)));
    saved.map_err(|fault| match fault {
        Fault::Known(reason) => reason,
        Fault::Io(error) => format!(
            "could not write the retired WAL generation of {shown} under {}: {error}",
            unfinished.display()
        ),
    })?;
    Ok(folder)
}

enum Fault {
    Known(String),
    /// The text of an error of the system.
    Io(String),
}

impl Fault {
    /// An error of a call that got these files.
    fn of<'a>(names: &'a [&'a Path]) -> impl Fn(io::Error) -> Self + 'a {
        move |error| Self::Io(os_error(&error, names))
    }
}

/// An error of a file that is open already. Python shows no name for it.
impl From<io::Error> for Fault {
    fn from(error: io::Error) -> Self {
        Self::Io(os_error(&error, &[]))
    }
}

fn reserve(path: &Path, now: DateTime<Utc>) -> Result<(PathBuf, PathBuf), String> {
    let time = now.format("%Y%m%d-%H%M%S");
    let name = format!(".retired-wal-{time}-{}", process::id());
    let mut folder = beside(path, &name);
    let mut number = 0;
    loop {
        let unfinished = beside(&folder, ".partial");
        match fs::create_dir(&unfinished) {
            Ok(()) if !folder.exists() => return Ok((folder, unfinished)),
            Ok(()) => {
                fs::remove_dir(&unfinished).ok();
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => {
                return Err(format!(
                    "could not write the retired WAL generation of {} under {}: {}",
                    path.display(),
                    unfinished.display(),
                    os_error(&error, &[&unfinished])
                ));
            }
        }
        number += 1;
        folder = beside(path, &format!("{name}-{number}"));
    }
}

/// Hermes calls this only for files that `SQLite` does not lock.
fn sync(path: &Path) -> Result<(), Fault> {
    Ok(File::open(path).map_err(Fault::of(&[path]))?.sync_all()?)
}

#[cfg(target_os = "linux")]
fn descriptor(id: FileId) -> Option<std::os::fd::RawFd> {
    super::range_locks::own_files()
        .into_iter()
        .find_map(|(number, own)| (own == id).then_some(number))
}

#[cfg(target_os = "linux")]
fn open_log(id: FileId) -> io::Result<Option<File>> {
    use rustix::fs::{Mode, OFlags, fstat, open};
    use std::os::fd::AsRawFd;

    let Some(number) = descriptor(id) else {
        return Ok(None);
    };
    let path = PathBuf::from(format!("/proc/self/fd/{number}"));
    match File::open(&path) {
        Err(error) if error.kind() == io::ErrorKind::PermissionDenied => {
            let pinned = open(&path, OFlags::PATH | OFlags::CLOEXEC, Mode::empty())?;
            let stat = fstat(&pinned)?;
            if stat.st_dev != id.device || stat.st_ino != id.inode {
                return Ok(None);
            }
            super::private::restrict_pinned(&pinned, &path)?;
            File::open(format!("/proc/self/fd/{}", pinned.as_raw_fd())).map(Some)
        }
        result => result.map(Some),
    }
}

#[cfg(not(target_os = "linux"))]
fn open_log(_id: FileId) -> io::Result<Option<File>> {
    Ok(None)
}

struct Rescue<'a> {
    path: &'a Path,
    name: String,
    folder: &'a Path,
}

impl Rescue<'_> {
    fn save(
        &self,
        lost: SideFiles,
        (log_id, log, log_size): (FileId, &File, u64),
        moment: Moment,
    ) -> Result<(), Fault> {
        let captured_at = Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string();
        let log_name = format!("{}{LOG}", self.name);
        let mut of_log = self.write(&log_name, log_size, |start, length| {
            let mut bytes = vec![0; length];
            let count = log.read_at(&mut bytes, start)?;
            bytes.truncate(count);
            Ok(bytes)
        })?;
        of_log["identity"] = numbers(log_id);
        let now = SideFiles::of(self.path);
        // SQLite can make this file again from the log.
        let of_memory = lost
            .shared_memory
            .map(|id| self.save_shared_memory(id))
            .transpose()?;
        let at_path = [(LOG, now.log), (SHARED_MEMORY, now.shared_memory)]
            .into_iter()
            .filter_map(|(suffix, id)| Some((suffix.to_owned(), numbers(id?))));
        let of_database = self.save_database()?;
        let mut manifest = json!({
            "version": 1,
            "database": self.path.to_string_lossy(),
            "trigger": moment.name(),
            "pid": process::id(),
            "captured_at": captured_at,
            // Hermes writes the version of its Python here.
            "python": null,
            "sqlite": rusqlite::version(),
            "wal": of_log,
            "shm": of_memory,
            "path_generation_at_capture": at_path.collect::<Value>(),
            "note": "Frames in the captured WAL were committed by the retired generation. Whether they belong on top \
                of the main file now at the path is an operator decision; inspect the copied image with `hermes \
                sessions recover --inspect-only` first.",
            "main": of_database,
        });
        manifest.sort_all_objects();
        let path = self.folder.join("manifest.json");
        let mut file = File::create(&path).map_err(Fault::of(&[&path]))?;
        file.write_all(format!("{manifest:#}").as_bytes())?;
        file.sync_all()?;
        Ok(())
    }

    #[cfg(not(target_os = "linux"))]
    fn save_shared_memory(&self, _id: FileId) -> Result<Value, Fault> {
        Ok(Value::Null)
    }

    #[cfg(target_os = "linux")]
    fn save_shared_memory(&self, id: FileId) -> Result<Value, Fault> {
        use nix::{
            sys::stat::fstat,
            unistd::{Whence, lseek, read},
        };
        use std::sync::{Mutex, PoisonError};

        static COPYING: Mutex<()> = Mutex::new(());
        let _guard = COPYING.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(fd) = descriptor(id) else {
            return Ok(Value::Null);
        };
        let stat = || {
            fstat(fd)
                .ok()
                .filter(|info| info.st_dev == id.device && info.st_ino == id.inode)
        };
        let Some(size) = stat().and_then(|info| u64::try_from(info.st_size).ok()) else {
            return Ok(Value::Null);
        };
        let name = format!("{}{SHARED_MEMORY}", self.name);
        let result = self.write(&name, size, |start, length| {
            let mut bytes = vec![0; length];
            lseek(
                fd,
                start.try_into().map_err(io::Error::other)?,
                Whence::SeekSet,
            )?;
            let count = read(fd, &mut bytes)?;
            bytes.truncate(count);
            Ok(bytes)
        });
        if stat().is_none() {
            if result.is_ok() {
                fs::remove_file(self.folder.join(name))?;
            }
            return Ok(Value::Null);
        }
        match result {
            Ok(mut copy) => {
                copy["identity"] = numbers(id);
                Ok(copy)
            }
            Err(Fault::Io(_)) => Ok(Value::Null),
            Err(error) => Err(error),
        }
    }

    fn save_database(&self) -> Result<Value, Fault> {
        let Ok(header) = read_open_file(self.path, 0, HEADER_LENGTH) else {
            return Err(Fault::Known(format!(
                "cannot read the main image header of {}",
                self.path.display()
            )));
        };
        let metadata = fs::metadata(self.path).map_err(Fault::of(&[self.path]))?;
        let size = metadata.len();
        let identity = FileId::of(self.path);
        let mut database = if size <= LARGEST_COPY {
            let mut copy = self.write(&self.name, size, |start, length| {
                read_open_file(self.path, start, length)
            })?;
            copy["mode"] = "copied".into();
            copy
        } else {
            let name = format!("{}.header", self.name);
            let path = self.folder.join(&name);
            fs::write(&path, &header).map_err(Fault::of(&[&path]))?;
            sync(&path)?;
            json!({"mode": "header_only", "file": name, "bytes": header.len()})
        };
        database["identity"] = identity.map_or(Value::Null, numbers);
        database["size"] = size.into();
        database["header"] = header_values(&header);
        Ok(database)
    }

    /// Copies a file with a check sum.
    fn write(
        &self,
        name: &str,
        size: u64,
        read: impl Fn(u64, usize) -> io::Result<Vec<u8>>,
    ) -> Result<Value, Fault> {
        let path = self.folder.join(name);
        let unfinished = beside(&path, ".part");
        let copy = || {
            let mut file = File::create(&unfinished).map_err(Fault::of(&[&unfinished]))?;
            let mut sum = Sha256::new();
            let mut start = 0;
            while start < size {
                let rest = usize::try_from(size - start).unwrap_or(CHUNK);
                let chunk = read(start, rest.min(CHUNK))?;
                if chunk.is_empty() {
                    return Err(Fault::Known(format!(
                        "short read copying {name}: {start} of {size} bytes — the retired generation is NOT fully \
                     captured; the handle stays open for a retry"
                    )));
                }
                file.write_all(&chunk)?;
                sum.update(&chunk);
                start += u64::try_from(chunk.len()).map_err(io::Error::other)?;
            }
            file.sync_all()?;
            fs::rename(&unfinished, &path).map_err(Fault::of(&[&unfinished, &path]))?;
            let sum = base16ct::lower::encode_string(&sum.finalize());
            Ok(json!({"file": name, "bytes": start, "sha256": sum}))
        };
        copy().map_err(|fault| {
            if let Err(error) = fs::remove_file(&unfinished)
                && error.kind() != io::ErrorKind::NotFound
            {
                return Fault::Known(os_error(&error, &[&unfinished]));
            }
            fault
        })
    }
}

fn numbers(id: FileId) -> Value {
    json!([id.device, id.inode])
}

fn header_values(bytes: &[u8]) -> Value {
    let header = Header::new(bytes).filter(|_| bytes.len() >= HEADER_LENGTH);
    let Some(header) = header else {
        return json!({"valid": false});
    };
    json!({
        "valid": true,
        "page_size": header.page_size(),
        "change_counter": header.number(24),
        "page_count": header.number(28),
        "user_version": header.number(60),
        "application_id": header.number(68),
        "version_valid_for": header.number(92),
    })
}

#[cfg(target_os = "linux")]
#[cfg(test)]
mod tests {
    use rusqlite::Connection;

    use super::*;

    fn database(path: &Path, text: &str) -> Connection {
        let conn = Connection::open(path).unwrap();
        conn.execute_batch(&format!(
            "PRAGMA journal_mode=WAL; CREATE TABLE a (b); INSERT INTO a VALUES ('{text}')"
        ))
        .unwrap();
        conn
    }

    /// The case of `test_capture_selects_the_recorded_inode_not_the_pathname` in Hermes: two deleted logs had the same
    /// name.
    #[test]
    fn only_the_log_with_the_right_number_is_saved() -> Result<(), Box<dyn std::error::Error>> {
        let home = tempfile::tempdir()?;
        let [path, other_path] = ["state.db", "other.db"].map(|name| home.path().join(name));
        let (log, memory) = (beside(&path, LOG), beside(&path, SHARED_MEMORY));
        let _conn = database(&path, "own");
        let lost = SideFiles::of(&path);
        let content = fs::read(&log)?;
        fs::remove_file(&log)?;
        fs::remove_file(&memory)?;
        let _other = database(&other_path, "other");
        fs::rename(beside(&other_path, LOG), &log)?;
        fs::remove_file(&log)?;

        let folder = save(&path, lost, Moment::Write)?;
        assert_eq!(fs::read(folder.join("state.db-wal"))?, content);
        let manifest: Value = serde_json::from_slice(&fs::read(folder.join("manifest.json"))?)?;
        for (key, suffix) in [("main", ""), ("wal", LOG), ("shm", SHARED_MEMORY)] {
            let bytes = fs::read(folder.join(format!("state.db{suffix}")))?;
            assert_eq!(manifest[key]["bytes"], bytes.len());
            let digest =
                base16ct::lower::decode_vec(manifest[key]["sha256"].as_str().unwrap()).unwrap();
            assert_eq!(digest, Sha256::digest(bytes).as_slice());
        }
        // The two files together have the text again, and nothing was in the database itself.
        let saved = Connection::open(folder.join("state.db"))?;
        let text: String = saved.query_one("SELECT b FROM a", [], |row| row.get(0))?;
        assert_eq!(text, "own");
        assert_ne!(save(&path, lost, Moment::Close)?, folder);
        Ok(())
    }

    #[test]
    fn close_saves_an_unreadable_deleted_log() -> Result<(), Box<dyn std::error::Error>> {
        use crate::{Store, StoreOptions};
        use std::os::unix::fs::PermissionsExt;

        let home = tempfile::tempdir()?;
        let path = home.path().join("state.db");
        let mut store = Store::open(&path, StoreOptions::default())?;
        store.write(|tx| {
            tx.execute(
                "INSERT INTO sessions (id, source, started_at) VALUES ('retired', 'cli', 1)",
                [],
            )?;
            Ok(())
        })?;
        let log = beside(&path, LOG);
        let bytes = fs::read(&log)?;
        assert_ne!(bytes, [0_u8; 0]);
        fs::set_permissions(&log, fs::Permissions::from_mode(0o000))?;
        fs::remove_file(log)?;
        store.close().unwrap();
        let folder = fs::read_dir(home.path())?
            .collect::<io::Result<Vec<_>>>()?
            .into_iter()
            .map(|entry| entry.path())
            .find(|path| path.join("manifest.json").is_file())
            .unwrap();
        assert_eq!(fs::read(folder.join("state.db-wal"))?, bytes);
        let saved = Connection::open(folder.join("state.db"))?;
        assert!(
            saved
                .prepare("SELECT 1 FROM sessions WHERE id='retired'")?
                .exists([])?
        );
        Ok(())
    }

    #[test]
    fn two_stores_capture_the_same_multi_chunk_log() -> Result<(), Box<dyn std::error::Error>> {
        use crate::{Store, StoreOptions};
        use std::{sync::Barrier, thread};

        let home = tempfile::tempdir()?;
        let path = home.path().join("state.db");
        let stores = [
            Store::open(&path, StoreOptions::default())?,
            Store::open(&path, StoreOptions::default())?,
        ];
        let writer = Connection::open(&path)?;
        writer.execute_batch("PRAGMA wal_autocheckpoint=0; CREATE TABLE payload (data); INSERT INTO payload VALUES (zeroblob(9000000))")?;
        drop(writer);
        let log = beside(&path, LOG);
        let bytes = fs::read(&log)?;
        assert!(bytes.len() > CHUNK);
        fs::remove_file(log)?;
        fs::remove_file(beside(&path, SHARED_MEMORY))?;
        let start = Barrier::new(2);
        thread::scope(|scope| {
            for store in stores {
                let start = &start;
                scope.spawn(move || {
                    start.wait();
                    store.close().unwrap();
                });
            }
        });
        let mut copies = 0;
        for entry in fs::read_dir(home.path())? {
            let folder = entry?.path();
            if folder.join("manifest.json").exists() {
                assert_eq!(fs::read(folder.join("state.db-wal"))?, bytes);
                copies += 1;
            }
        }
        assert_eq!(copies, 2);
        Ok(())
    }

    #[test]
    fn each_folder_has_a_new_name() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("state.db");
        let name = format!("state.db.retired-wal-19700101-000000-{}", process::id());
        for (expected, made) in [("", ""), ("-1", ".partial"), ("-2", ""), ("-3", "")] {
            let (folder, staged) = reserve(&path, DateTime::UNIX_EPOCH).unwrap();
            assert!(staged.is_dir());
            assert_eq!(folder, home.path().join(format!("{name}{expected}")));
            if made.is_empty() {
                fs::rename(staged, folder).unwrap();
            }
        }
    }

    #[test]
    fn incomplete_copies_leave_no_partial_file() {
        let home = tempfile::tempdir().unwrap();
        let rescue = Rescue {
            path: home.path(),
            name: "state.db".into(),
            folder: home.path(),
        };
        let name = "state.db-shm";
        assert!(matches!(
            rescue.write(name, 1, |_, _| Ok(vec![])),
            Err(Fault::Known(_))
        ));
        assert!(matches!(
            rescue.write(name, 1, |_, _| Err(io::Error::other("disk"))),
            Err(Fault::Io(_))
        ));
        assert_eq!(fs::read_dir(home.path()).unwrap().count(), 0);
    }

    #[test]
    fn a_log_without_a_known_number_is_not_guessed() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("state.db");
        let _conn = database(&path, "own");
        let id = FileId {
            device: 1,
            inode: 1,
        };
        let unknown = SideFiles {
            log: Some(id),
            shared_memory: None,
        };
        for (lost, expected) in [
            (SideFiles::default(), "refusing to guess it by pathname"),
            (unknown, "no longer holds the retired WAL inode (1, 1)"),
        ] {
            let error = save(&path, lost, Moment::Write).unwrap_err();
            assert!(error.contains(expected), "{error}");
        }
        assert_eq!(fs::read_dir(home.path()).unwrap().count(), 3);
    }
}
