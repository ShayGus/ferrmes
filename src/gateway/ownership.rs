//! Makes sure that one gateway serves a home, and tells other programs which one it is.
//!
//! `gateway.lock` is the proof: the gateway holds a lock on it until it ends. The file itself stays,
//! because a second gateway could then lock a new file with the same name. Only a file that this
//! user cannot use and that nobody locks is replaced.

use std::{
    env, fs,
    fs::{File, Metadata, OpenOptions, Permissions, TryLockError},
    io::{self, Seek},
    os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt, fchown},
    path::{Path, PathBuf},
    process,
};

use chrono::{DateTime, TimeDelta, Utc};
use rustix::{fs::OFlags, io::Errno, process::Pid};
use serde::Serialize;
use serde_json::{Value, json};
use tempfile::NamedTempFile;

use super::{HERMES_VERSION, home::ProfileHome, ids::ProfileId};

/// What each record says about its process.
const KIND: &str = "hermes-gateway";
const ONLY_OWNER: u32 = 0o600;
const FOR_OTHERS: u32 = 0o077;
/// The rights that Hermes asks for. The umask of the user takes some of them away.
const FOR_A_PROCESS_FILE: u32 = 0o777;
const FOR_A_STATE_FILE: u32 = 0o666;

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
    pidns: Option<String>,
}

impl ProcessRecord {
    fn of_this_process(home: &ProfileHome) -> Self {
        Self {
            pid: process::id(),
            kind: KIND,
            argv: env::args_os()
                .map(|arg| arg.to_string_lossy().into_owned())
                .collect(),
            start_time: process_stat("self").map(|(_, start_time)| start_time),
            hermes_home: home.id().clone(),
            pidns: pid_namespace(),
        }
    }
}

/// The numbers of processes have a meaning only inside one namespace, such as a container.
fn pid_namespace() -> Option<String> {
    let namespace = fs::metadata("/proc/self/ns/pid").ok()?;
    Some(namespace.ino().to_string())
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
        owner.write_process()?;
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

    /// Writes that the gateway runs.
    pub(super) fn announce(&self) -> Result<(), OwnershipError> {
        self.write_state(&self.status())
    }

    /// Writes the last state of the gateway, and removes the process file.
    ///
    /// The last state is `running` after a signal that nobody planned: a container starts such a gateway
    /// again.
    pub(super) fn release(
        &self,
        gateway_state: &'static str,
        exit_reason: Option<String>,
    ) -> Result<(), OwnershipError> {
        let status = RuntimeStatus {
            gateway_state,
            exit_reason,
            ..self.status()
        };
        self.write_state(&status)?;
        self.remove_process()
    }

    /// Writes a new process file. One that is there is from a gateway that was killed.
    fn write_process(&self) -> Result<(), OwnershipError> {
        Self::remove_file(&self.pid_path)?;
        let write = || {
            let file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(FOR_A_PROCESS_FILE)
                .open(&self.pid_path)?;
            serde_json::to_writer(file, &self.process).map_err(|error| {
                // A part of a record is of no use. The first error is the one to report.
                fs::remove_file(&self.pid_path).ok();
                error.into()
            })
        };
        write().map_err(|source| OwnershipError::Write {
            path: self.pid_path.clone(),
            source,
        })
    }

    /// Removes the process file, unless it is the one of a gateway that took the place of this one.
    pub(super) fn remove_process(&self) -> Result<(), OwnershipError> {
        let pid = read_record(&self.pid_path).and_then(|record| recorded_pid(&record));
        if pid.is_some_and(|pid| pid != i64::from(self.process.pid)) {
            return Ok(());
        }
        Self::remove_file(&self.pid_path)
    }

    fn remove_file(path: &Path) -> Result<(), OwnershipError> {
        match fs::remove_file(path) {
            // `hermes gateway stop` can remove it first.
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            removed => removed.map_err(|source| OwnershipError::Write {
                path: path.to_owned(),
                source,
            }),
        }
    }

    /// Replaces the state file. The new one has the owner and the rights of the old one. A link stays,
    /// and its file is replaced.
    fn write_state(&self, status: &RuntimeStatus) -> Result<(), OwnershipError> {
        let write = || {
            let path = self.state_path.canonicalize();
            let path = path.as_ref().unwrap_or(&self.state_path);
            let old = fs::metadata(path).ok();
            let file = tempfile::Builder::new()
                .permissions(Permissions::from_mode(FOR_A_STATE_FILE))
                .tempfile_in(folder_of(path)?)?;
            if let Some(old) = old {
                // Only root can give a file away. For others the owner is the same already.
                fchown(file.as_file(), Some(old.uid()), Some(old.gid())).ok();
                file.as_file().set_permissions(old.permissions())?;
            }
            persist(file, path, |file| {
                serde_json::to_writer(file, status).map_err(io::Error::from)
            })
        };
        write().map_err(|source| OwnershipError::Write {
            path: self.state_path.clone(),
            source,
        })
    }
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

/// The gateway that holds the lock of a home.
pub(super) struct RunningGateway {
    pub(super) pid: i64,
    pub(super) start_time: Option<u64>,
    /// A client started it with `--sessions-only`, and its record proves that it is the gateway of this
    /// home. Another gateway may end only such a process.
    pub(super) gives_way: bool,
}

impl RunningGateway {
    /// Finds the gateway of this home, if it left its number.
    pub(super) fn find(home: &ProfileHome) -> Option<Self> {
        let lock = home.path().join("gateway.lock");
        if is_locked(&lock) == Some(false) {
            return None;
        }
        let process_file = read_record(&home.path().join("gateway.pid"));
        let gives_way = process_file
            .as_ref()
            .is_some_and(|record| proves_a_gateway_for_chats(record, home));
        let records = process_file.into_iter().chain(read_record(&lock));
        let record = records
            .filter(is_record_of_a_running_process)
            .find(|record| is_of_a_gateway(record, home))?;
        Some(Self {
            pid: recorded_pid(&record)?,
            start_time: record["start_time"].as_u64(),
            gives_way,
        })
    }

    pub(super) fn is_alive(&self) -> bool {
        is_record_of_a_running_process(&json!({"pid": self.pid, "start_time": self.start_time}))
    }
}

/// The state file of a gateway that runs, if the gateway wrote it a moment ago.
pub(super) fn fresh_state(home: &ProfileHome) -> Option<Value> {
    const LONGEST_AGE: TimeDelta = TimeDelta::seconds(120);
    let state = read_record(&home.path().join("gateway_state.json"))?;
    let written = DateTime::parse_from_rfc3339(state["updated_at"].as_str()?).ok()?;
    let is_fresh = Utc::now().signed_duration_since(written) <= LONGEST_AGE;
    (is_fresh && is_record_of_a_running_process(&state)).then_some(state)
}

/// Whether a record names this home, or no home, as older versions did.
fn is_of_this_home(record: &Value, home: &ProfileHome) -> bool {
    match record["hermes_home"].as_str() {
        None | Some("") => true,
        Some(named) => Path::new(named)
            .canonicalize()
            .is_ok_and(|named| named == home.path()),
    }
}

/// Whether the running process of a record can be the gateway of this home. Each gateway writes its own
/// record, so the same number and the same start time are the same process.
fn is_of_a_gateway(record: &Value, home: &ProfileHome) -> bool {
    let is_our_number = match (record["pidns"].as_str(), pid_namespace()) {
        (Some(recorded), Some(ours)) => recorded == ours,
        _ => true,
    };
    is_our_number && is_of_this_home(record, home)
}

/// Whether a record proves that its process is the gateway of this home, and that a client started it
/// with `--sessions-only`. Each part must be there, because another gateway may end this process.
fn proves_a_gateway_for_chats(record: &Value, home: &ProfileHome) -> bool {
    let live = recorded_pid(record).and_then(|pid| process_stat(&pid.to_string()));
    let has_home = record["hermes_home"]
        .as_str()
        .is_some_and(|home| !home.is_empty());
    record["kind"] == KIND
        && record["argv"]
            .as_array()
            .is_some_and(|argv| argv.iter().any(|word| word == "--sessions-only"))
        && live.is_some_and(|(_, start_time)| record["start_time"] == start_time)
        && has_home
        && is_of_a_gateway(record, home)
}

/// Whether a process holds this lock. `None` when nobody can say.
pub(super) fn is_locked(path: &Path) -> Option<bool> {
    match File::options().read(true).write(true).open(path) {
        Ok(file) => Some(matches!(file.try_lock(), Err(TryLockError::WouldBlock))),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Some(false),
        Err(_) => None,
    }
}

fn read_record(path: &Path) -> Option<Value> {
    serde_json::from_slice(&fs::read(path).ok()?).ok()
}

/// Whether the process in a `gateway.pid` file runs. A file that cannot be read names no process.
fn is_alive(pid_file: &Path) -> bool {
    read_record(pid_file).is_some_and(|record| is_record_of_a_running_process(&record))
}

fn is_record_of_a_running_process(record: &Value) -> bool {
    let Some(pid) = recorded_pid(record)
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

/// The number of the process in a record. Old versions of Hermes wrote only the number.
fn recorded_pid(record: &Value) -> Option<i64> {
    record.as_i64().or_else(|| record["pid"].as_i64())
}

/// Replaces a file in one step, so that a reader never sees a part of it. Only the user can read it.
pub(super) fn replace_file(
    path: &Path,
    write: impl FnOnce(&mut NamedTempFile) -> io::Result<()>,
) -> io::Result<()> {
    persist(NamedTempFile::new_in(folder_of(path)?)?, path, write)
}

fn folder_of(path: &Path) -> io::Result<&Path> {
    path.parent().ok_or(io::ErrorKind::InvalidInput.into())
}

fn persist(
    mut file: NamedTempFile,
    path: &Path,
    write: impl FnOnce(&mut NamedTempFile) -> io::Result<()>,
) -> io::Result<()> {
    write(&mut file)?;
    file.as_file().sync_all()?;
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
    /// Hermes writes to the file behind the link, see `atomic_replace`.
    #[test]
    fn a_state_file_that_is_a_link_stays_a_link() {
        let folder = tempfile::tempdir().unwrap();
        let home = ProfileHome::open(crate::gateway::home::HomeSources {
            profile: None,
            hermes_home: Some(folder.path().join("home")),
            user_home: None,
        })
        .unwrap();
        let (link, target) = (
            home.path().join("gateway_state.json"),
            folder.path().join("target"),
        );
        fs::write(&target, "{}").unwrap();
        symlink(&target, &link).unwrap();
        Ownership::claim(&home).unwrap().announce().unwrap();
        assert!(link.is_symlink());
        assert_eq!(read_record(&target).unwrap()["gateway_state"], "running");
    }
}
