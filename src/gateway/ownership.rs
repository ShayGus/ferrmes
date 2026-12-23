//! Makes sure that one gateway serves a home, and tells other programs which one it is.
//!
//! `gateway.lock` is the proof: the gateway holds a lock on it until it ends. The file itself stays,
//! because a second gateway could then lock a new file with the same name. Only a file that this
//! user cannot use and that nobody locks is replaced.

use std::{
    env, fs,
    fs::{File, Metadata, OpenOptions, Permissions, TryLockError},
    io::{self, Seek, Write},
    os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    process,
};

use rustix::{fs::OFlags, io::Errno, process::Pid};
use serde::Serialize;
use serde_json::Value;
use tempfile::NamedTempFile;

use super::{health::read_object, home::ProfileHome, ids::ProfileId};

const ONLY_OWNER: u32 = 0o600;
const FOR_OTHERS: u32 = 0o077;

#[derive(Debug, thiserror::Error)]
pub(crate) enum OwnershipError {
    #[error("a gateway already runs for this home ({lock} is locked)", lock = .0.display())]
    AlreadyRunning(PathBuf),
    #[error("{path} must be a normal file that belongs to this user", path = .0.display())]
    UnsafeLock(PathBuf),
    /// The text is from Hermes (MIT, see test-kit/HERMES-LICENSE).
    #[error(
        "foreign_stale_lock: {path} is not readable by this user (left by a gateway run as root?) \
         and cannot be proven unheld. If `sudo lsof {path}` lists no process, run `sudo rm {path}`.",
        path = .0.display()
    )]
    ForeignLock(PathBuf),
    #[error("cannot write {path}", path = .path.display())]
    Write { path: PathBuf, source: io::Error },
}

/// What Hermes writes about the process in all three files.
#[derive(Clone, Debug, Serialize)]
pub(super) struct ProcessRecord {
    pub(super) pid: u32,
    pub(super) kind: &'static str,
    argv: Vec<String>,
    /// Clock ticks from the start of the computer to the start of the process, on Linux.
    pub(super) start_time: Option<u64>,
    pub(super) hermes_home: ProfileId,
    pub(super) pidns: Option<String>,
}

impl ProcessRecord {
    fn of_this_process(home: &ProfileHome) -> Self {
        Self::of(process::id(), home.id().clone())
    }

    /// The gateway of this home has the process number `pid`. The Hermes tests are such a gateway.
    pub(super) fn of(pid: u32, home: ProfileId) -> Self {
        Self {
            pid,
            kind: "hermes-gateway",
            argv: env::args_os()
                .map(|arg| arg.to_string_lossy().into_owned())
                .collect(),
            start_time: process_stat(&pid.to_string()).map(|(_, start_time)| start_time),
            hermes_home: home,
            pidns: fs::metadata("/proc/self/ns/pid")
                .ok()
                .map(|namespace| namespace.ino().to_string()),
        }
    }
}

/// The state letter and the start time of a process, on Linux.
pub(super) fn process_stat(process: &str) -> Option<(String, u64)> {
    const FIELDS_BETWEEN: usize = 18;
    let stat = fs::read_to_string(format!("/proc/{process}/stat")).ok()?;
    // The second field is the program name in brackets, and it can hold spaces.
    let (_, fields) = stat.rsplit_once(')')?;
    let mut fields = fields.split_whitespace();
    let state = fields.next()?.to_owned();
    let start_time = fields.nth(FIELDS_BETWEEN)?.parse().ok()?;
    Some((state, start_time))
}

/// When a process began, in seconds from 1970, on Linux. `None` if there is no such process.
pub(super) fn birth(pid: u32) -> Option<f64> {
    let (_, ticks) = process_stat(&pid.to_string())?;
    let computer = fs::read_to_string("/proc/stat").ok()?;
    let boot = computer
        .lines()
        .find_map(|line| line.strip_prefix("btime "))?;
    #[expect(clippy::cast_precision_loss, reason = "both numbers are small")]
    let since_boot = ticks as f64 / rustix::param::clock_ticks_per_second() as f64;
    Some(since_boot + boot.trim().parse::<f64>().ok()?)
}

/// The right to serve one home. It ends when this value is dropped.
#[derive(Debug)]
pub(super) struct Ownership {
    /// Holds the lock.
    _lock: File,
    process: ProcessRecord,
    pid_path: PathBuf,
}

impl Ownership {
    pub(super) fn claim(home: &ProfileHome) -> Result<Self, OwnershipError> {
        let lock_path = home.path().join("gateway.lock");
        let process = ProcessRecord::of_this_process(home);
        let lock = lock(&lock_path, &process)?;
        let owner = Self {
            _lock: lock,
            process,
            pid_path: home.path().join("gateway.pid"),
        };
        write_record(&owner.pid_path, &owner.process)?;
        Ok(owner)
    }

    pub(super) fn process(&self) -> &ProcessRecord {
        &self.process
    }

    /// Removes the process file. A new gateway that took the place of this one keeps its own file.
    pub(super) fn release(&self) -> Result<(), OwnershipError> {
        let is_of_another = read_object(&self.pid_path)
            .is_some_and(|record| record.get("pid") != Some(&self.process.pid.into()));
        if is_of_another {
            return Ok(());
        }
        match fs::remove_file(&self.pid_path) {
            // `hermes gateway stop` can remove it first.
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            removed => removed.map_err(|source| OwnershipError::Write {
                path: self.pid_path.clone(),
                source,
            }),
        }
    }
}

fn write_record(path: &Path, record: &impl Serialize) -> Result<(), OwnershipError> {
    replace_file(path, |file| {
        serde_json::to_writer(file, record).map_err(io::Error::from)
    })
    .map_err(|source| OwnershipError::Write {
        path: path.to_owned(),
        source,
    })
}

fn lock(path: &Path, process: &ProcessRecord) -> Result<File, OwnershipError> {
    let failed = |source| OwnershipError::Write {
        path: path.to_owned(),
        source,
    };
    let mut file = match open_lock(path) {
        Err(error) if is_about_access(&error) && remove_unused_lock(path)? => open_lock(path)?,
        opened => opened?,
    };
    file.try_lock().map_err(|error| match error {
        TryLockError::WouldBlock => OwnershipError::AlreadyRunning(path.to_owned()),
        TryLockError::Error(source) => failed(source),
    })?;
    // Another gateway can have replaced the file before this one locked it.
    let locked = file.metadata().map_err(failed)?;
    if !fs::symlink_metadata(path).is_ok_and(|now| is_same_file(&now, &locked)) {
        return Err(OwnershipError::AlreadyRunning(path.to_owned()));
    }
    file.set_len(0).map_err(failed)?;
    file.rewind().map_err(failed)?;
    serde_json::to_writer(&file, process).map_err(|error| failed(error.into()))?;
    file.sync_all().map_err(failed)?;
    Ok(file)
}

fn open_lock(path: &Path) -> Result<File, OwnershipError> {
    let failed = |source| OwnershipError::Write {
        path: path.to_owned(),
        source,
    };
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(ONLY_OWNER)
        .custom_flags(OFlags::NOFOLLOW.bits().cast_signed())
        .open(path)
        .map_err(failed)?;
    let found = file.metadata().map_err(failed)?;
    let is_open_to_others = found.mode() & FOR_OTHERS != 0;
    if !found.is_file()
        || found.uid() != rustix::process::getuid().as_raw()
        || (is_open_to_others && found.nlink() != 1)
    {
        return Err(OwnershipError::UnsafeLock(path.to_owned()));
    }
    if is_open_to_others {
        file.set_permissions(Permissions::from_mode(ONLY_OWNER))
            .map_err(failed)?;
    }
    Ok(file)
}

fn is_about_access(error: &OwnershipError) -> bool {
    match error {
        OwnershipError::UnsafeLock(_) => true,
        OwnershipError::Write { source, .. } => source.kind() == io::ErrorKind::PermissionDenied,
        _ => false,
    }
}

/// Removes a lock file that this user cannot use, if it is clear that no gateway holds it.
/// Returns whether the file is gone. A gateway that ran as root can leave such a file.
fn remove_unused_lock(path: &Path) -> Result<bool, OwnershipError> {
    let failed = |source| OwnershipError::Write {
        path: path.to_owned(),
        source,
    };
    let found = fs::symlink_metadata(path).map_err(failed)?;
    if !found.is_file() || found.nlink() != 1 || is_alive(&path.with_file_name("gateway.pid")) {
        return Ok(false);
    }
    let flags = OFlags::NOFOLLOW | OFlags::NONBLOCK;
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(flags.bits().cast_signed())
        .open(path)
        .map_err(|error| match error.kind() {
            io::ErrorKind::PermissionDenied => OwnershipError::ForeignLock(path.to_owned()),
            _ => failed(error),
        })?;
    if !is_same_file(&file.metadata().map_err(failed)?, &found) || file.try_lock().is_err() {
        return Ok(false);
    }
    // The file stays locked until it is gone, so nobody can lock it after this check.
    let is_same = is_same_file(&fs::symlink_metadata(path).map_err(failed)?, &found);
    if is_same {
        fs::remove_file(path).map_err(failed)?;
    }
    Ok(is_same)
}

fn is_same_file(one: &Metadata, other: &Metadata) -> bool {
    (one.dev(), one.ino()) == (other.dev(), other.ino())
}

/// Whether the process in a `gateway.pid` file runs. A file that cannot be read names no process.
fn is_alive(pid_file: &Path) -> bool {
    let Some(record) = fs::read(pid_file)
        .ok()
        .and_then(|text| serde_json::from_slice::<Value>(&text).ok())
    else {
        return false;
    };
    // Old versions of Hermes wrote only the number.
    let pid = record.as_i64().or_else(|| record["pid"].as_i64());
    let Some(pid) = pid
        .and_then(|pid| i32::try_from(pid).ok())
        .and_then(Pid::from_raw)
    else {
        return false;
    };
    if rustix::process::test_kill_process(pid) == Err(Errno::SRCH) {
        return false;
    }
    let Some((state, start_time)) = process_stat(&pid.to_string()) else {
        return true;
    };
    // `Z` is a process that has ended. Another start time is a new process with an old number.
    state != "Z"
        && record["start_time"]
            .as_u64()
            .is_none_or(|recorded| recorded == start_time)
}

/// Replaces a file in one step, so that a reader never sees a part of it.
///
/// The file keeps its rights. The folder and the settings of the user give the rights of a new one.
pub(super) fn replace_file(
    path: &Path,
    write: impl FnOnce(&mut NamedTempFile) -> io::Result<()>,
) -> io::Result<()> {
    replace_file_with(path, 0o666, |file| {
        if let Ok(old) = fs::metadata(path) {
            file.as_file().set_permissions(old.permissions())?;
        }
        write(file)
    })
}

/// The same for a file that only this user can read.
pub(super) fn replace_private_file(
    path: &Path,
    write: impl FnOnce(&mut NamedTempFile) -> io::Result<()>,
) -> io::Result<()> {
    replace_file_with(path, ONLY_OWNER, write)
}

fn replace_file_with(
    path: &Path,
    mode: u32,
    write: impl FnOnce(&mut NamedTempFile) -> io::Result<()>,
) -> io::Result<()> {
    let folder = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    let mut file = tempfile::Builder::new()
        .permissions(Permissions::from_mode(mode))
        .tempfile_in(folder)?;
    write(&mut file)?;
    file.flush()?;
    file.persist(path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{chown, symlink};

    fn record() -> ProcessRecord {
        ProcessRecord {
            pid: 1,
            kind: "hermes-gateway",
            argv: Vec::new(),
            start_time: None,
            hermes_home: "/home".to_owned().into(),
            pidns: None,
        }
    }

    /// Makes a lock file that this user can read but not use, as after a gateway of another user.
    fn unusable_lock(path: &Path) {
        fs::write(path, r#"{"pid": 1}"#).unwrap();
        if rustix::process::getuid().is_root() {
            chown(path, Some(65534), None).unwrap();
        } else {
            fs::set_permissions(path, Permissions::from_mode(0o400)).unwrap();
        }
    }

    #[test]
    fn a_lock_that_is_a_link_or_has_a_second_name_is_refused() {
        let folder = tempfile::tempdir().unwrap();
        let (target, link, second) = (
            folder.path().join("target"),
            folder.path().join("link"),
            folder.path().join("second"),
        );
        fs::write(&target, "text").unwrap();
        symlink(&target, &link).unwrap();
        assert!(matches!(
            lock(&link, &record()),
            Err(OwnershipError::Write { .. })
        ));
        fs::hard_link(&target, &second).unwrap();
        assert!(matches!(
            lock(&second, &record()),
            Err(OwnershipError::UnsafeLock(_))
        ));
        assert_eq!(fs::read_to_string(&target).unwrap(), "text");
    }

    /// The case of `test_stale_unopenable_gateway_lock_is_replaced_on_boot` in Hermes.
    #[test]
    fn an_old_lock_that_this_user_cannot_use_is_replaced() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("gateway.lock");
        unusable_lock(&path);
        let _held = lock(&path, &record()).unwrap();
        let new = fs::metadata(&path).unwrap();
        assert_eq!(new.mode() & 0o777, ONLY_OWNER);
        assert_eq!(new.uid(), rustix::process::getuid().as_raw());
        assert!(
            fs::read_to_string(&path)
                .unwrap()
                .contains("hermes-gateway")
        );
    }

    /// The cases of `test_unusable_gateway_lock_held_or_linked_is_never_unlinked` in Hermes.
    #[test]
    fn a_lock_that_somebody_can_hold_is_never_replaced() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("gateway.lock");
        unusable_lock(&path);
        let inode = fs::metadata(&path).unwrap().ino();
        let is_refused = || lock(&path, &record()).is_err();

        let holder = File::open(&path).unwrap();
        holder.lock().unwrap();
        assert!(is_refused());
        holder.unlock().unwrap();

        let pid_file = folder.path().join("gateway.pid");
        fs::write(&pid_file, process::id().to_string()).unwrap();
        assert!(is_refused());
        fs::remove_file(&pid_file).unwrap();

        let second = folder.path().join("second");
        fs::hard_link(&path, &second).unwrap();
        assert!(is_refused());
        fs::remove_file(&second).unwrap();

        assert_eq!(fs::metadata(&path).unwrap().ino(), inode);
        assert!(!is_refused());
    }

    /// The case of `test_reserve_refuses_an_unreadable_lock_with_recovery_command` in Hermes.
    #[test]
    fn a_lock_that_this_user_cannot_read_is_refused_with_the_way_out() {
        if rustix::process::getuid().is_root() {
            // Root can read each file. Hermes leaves out this test for root too.
            return;
        }
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("gateway.lock");
        fs::write(&path, "").unwrap();
        fs::set_permissions(&path, Permissions::from_mode(0o000)).unwrap();
        let error = lock(&path, &record()).unwrap_err().to_string();
        assert!(error.starts_with("foreign_stale_lock: "), "{error}");
        assert!(error.contains(&format!("sudo rm {}", path.display())));
        assert!(path.exists());
    }

    #[test]
    fn a_process_file_names_a_process_that_runs_only_with_its_start_time() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("gateway.pid");
        let is_alive = |text: &str| {
            fs::write(&path, text).unwrap();
            is_alive(&path)
        };
        let pid = process::id();
        assert!(is_alive(&pid.to_string()));
        assert!(is_alive(&format!(
            r#"{{"pid": {pid}, "start_time": null}}"#
        )));
        for text in ["", "text", "{}", "0", "2147483647"] {
            assert!(!is_alive(text), "{text}");
        }
        #[cfg(target_os = "linux")]
        {
            let (_, start_time) = process_stat("self").unwrap();
            let record = |time| format!(r#"{{"pid": {pid}, "start_time": {time}}}"#);
            assert!(is_alive(&record(start_time)));
            assert!(!is_alive(&record(start_time + 1)));
        }
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn the_start_time_is_the_one_that_the_system_knows() {
        // Field 22 of /proc/self/stat. The name of the test program has no spaces.
        let stat = fs::read_to_string("/proc/self/stat").unwrap();
        let expected = stat.split(' ').nth(21).unwrap().parse().ok();
        assert_eq!(process_stat("self").map(|(_, time)| time), expected);
    }
}
