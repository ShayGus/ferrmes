//! Makes sure that one gateway serves a home, and tells other programs which one it is.
//!
//! `gateway.lock` is the proof: the gateway holds a lock on it until it ends. The file itself is
//! never deleted, because a second gateway could then lock a new file with the same name.

use std::{
    env, fs,
    fs::{File, OpenOptions, Permissions, TryLockError},
    io::{self, Seek, Write},
    os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    process,
};

use chrono::{DateTime, Utc};
use rustix::fs::OFlags;
use serde::Serialize;
use tempfile::NamedTempFile;

use super::{HERMES_VERSION, home::ProfileHome, ids::ProfileId};

const ONLY_OWNER: u32 = 0o600;

#[derive(Debug, thiserror::Error)]
pub(crate) enum OwnershipError {
    #[error("a gateway already runs for this home ({lock} is locked)", lock = .0.display())]
    AlreadyRunning(PathBuf),
    #[error("{path} must be a normal file that belongs to this user", path = .0.display())]
    UnsafeLock(PathBuf),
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
    pidns: Option<String>,
}

impl ProcessRecord {
    fn of_this_process(home: &ProfileHome) -> Self {
        Self {
            pid: process::id(),
            kind: "hermes-gateway",
            argv: env::args_os()
                .map(|arg| arg.to_string_lossy().into_owned())
                .collect(),
            start_time: start_time(),
            hermes_home: home.id().clone(),
            pidns: fs::metadata("/proc/self/ns/pid")
                .ok()
                .map(|namespace| namespace.ino().to_string()),
        }
    }
}

fn start_time() -> Option<u64> {
    const FIELDS_FROM_STATE_TO_START_TIME: usize = 19;
    let stat = fs::read_to_string("/proc/self/stat").ok()?;
    // The second field is the program name in brackets, and it can hold spaces.
    let (_, fields) = stat.rsplit_once(')')?;
    fields
        .split_whitespace()
        .nth(FIELDS_FROM_STATE_TO_START_TIME)?
        .parse()
        .ok()
}

/// The content of `gateway_state.json` and the answer to the control verb `status`.
#[derive(Clone, Debug, Serialize)]
pub(super) struct RuntimeStatus {
    #[serde(flatten)]
    process: ProcessRecord,
    gateway_state: &'static str,
    exit_reason: Option<String>,
    restart_requested: bool,
    platforms: serde_json::Map<String, serde_json::Value>,
    updated_at: DateTime<Utc>,
    code_sha: Option<String>,
    code_version: &'static str,
}

/// The right to serve one home. It ends when this value is dropped.
#[derive(Debug)]
pub(super) struct Ownership {
    /// Holds the lock.
    _lock: File,
    process: ProcessRecord,
    pid_path: PathBuf,
    state_path: PathBuf,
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
            state_path: home.path().join("gateway_state.json"),
        };
        write_record(&owner.pid_path, &owner.process)?;
        write_record(&owner.state_path, &owner.status())?;
        Ok(owner)
    }

    pub(super) fn process(&self) -> &ProcessRecord {
        &self.process
    }

    pub(super) fn status(&self) -> RuntimeStatus {
        RuntimeStatus {
            process: self.process.clone(),
            gateway_state: "running",
            exit_reason: None,
            restart_requested: false,
            platforms: serde_json::Map::new(),
            updated_at: Utc::now(),
            code_sha: None,
            code_version: HERMES_VERSION,
        }
    }

    /// Writes that the gateway has stopped, and removes the process file.
    pub(super) fn release(&self, exit_reason: Option<String>) -> Result<(), OwnershipError> {
        let status = RuntimeStatus {
            gateway_state: "stopped",
            exit_reason,
            ..self.status()
        };
        write_record(&self.state_path, &status)?;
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
    let mut file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(ONLY_OWNER)
        .custom_flags(OFlags::NOFOLLOW.bits().cast_signed())
        .open(path)
        .map_err(failed)?;
    let found = file.metadata().map_err(failed)?;
    if !found.is_file() || found.uid() != rustix::process::getuid().as_raw() || found.nlink() != 1 {
        return Err(OwnershipError::UnsafeLock(path.to_owned()));
    }
    file.try_lock().map_err(|error| match error {
        TryLockError::WouldBlock => OwnershipError::AlreadyRunning(path.to_owned()),
        TryLockError::Error(source) => failed(source),
    })?;
    file.set_permissions(Permissions::from_mode(ONLY_OWNER))
        .map_err(failed)?;
    file.set_len(0).map_err(failed)?;
    file.rewind().map_err(failed)?;
    serde_json::to_writer(&file, process).map_err(|error| failed(error.into()))?;
    file.sync_all().map_err(failed)?;
    Ok(file)
}

/// Replaces a file in one step, so that a reader never sees a part of it. Only the user can read it.
pub(super) fn replace_file(
    path: &Path,
    write: impl FnOnce(&mut NamedTempFile) -> io::Result<()>,
) -> io::Result<()> {
    let folder = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    let mut file = NamedTempFile::new_in(folder)?;
    write(&mut file)?;
    file.flush()?;
    file.persist(path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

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
        let process = ProcessRecord {
            pid: 1,
            kind: "hermes-gateway",
            argv: Vec::new(),
            start_time: None,
            hermes_home: "/home".to_owned().into(),
            pidns: None,
        };
        assert!(matches!(
            lock(&link, &process),
            Err(OwnershipError::Write { .. })
        ));
        fs::hard_link(&target, &second).unwrap();
        assert!(matches!(
            lock(&second, &process),
            Err(OwnershipError::UnsafeLock(_))
        ));
        assert_eq!(fs::read_to_string(&target).unwrap(), "text");
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn the_start_time_is_the_one_that_the_system_knows() {
        // Field 22 of /proc/self/stat. The name of the test program has no spaces.
        let stat = fs::read_to_string("/proc/self/stat").unwrap();
        let expected = stat.split(' ').nth(21).unwrap().parse().ok();
        assert_eq!(start_time(), expected);
    }
}
