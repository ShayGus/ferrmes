//! The profile lock held by the gateway or exclusive storage maintenance.
//! Behavior and diagnostics from Hermes v1.0.8 (MIT, see test-kit/HERMES-LICENSE).

use crate::{hermes_format::show_path, holders};
use rustix::{fs::OFlags, io::Errno, process::Pid};
use serde::Serialize;
use serde_json::Value;
use std::{
    fs::{self, File, Metadata, OpenOptions, Permissions, TryLockError},
    io::{self, Seek},
    os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    process::Command,
};

const ONLY_OWNER: u32 = 0o600;
const FOR_OTHERS: u32 = 0o077;

#[derive(Debug, thiserror::Error)]
pub enum OwnershipError {
    #[error("a gateway already runs for this home ({lock} is locked)", lock = show_path(.0))]
    AlreadyRunning(PathBuf),
    #[error("unsafe gateway lock owner or type")]
    UnsafeLock,
    #[error("unsafe gateway lock link count")]
    UnsafeLinks,
    /// The text is from Hermes (MIT, see test-kit/HERMES-LICENSE).
    #[error(
        "foreign_stale_lock: {path} is not readable by this user (left by a gateway run as root?) \
         and cannot be proven unheld. If `sudo lsof {path}` lists no process, run `sudo rm {path}`.",
        path = show_path(.0)
    )]
    ForeignLock(PathBuf),
    #[error("cannot write {path}", path = show_path(.path))]
    Write { path: PathBuf, source: io::Error },
}

/// What the system says about a process.
pub struct ProcessStat {
    /// `Z` is a process that has ended.
    pub state: String,
    pub parent: i64,
    /// Clock ticks from the start of the computer on Linux, and hundredths of a second from 1970 on macOS. These are the
    /// numbers in the records of Hermes.
    pub start_time: u64,
}

/// `process` is a number or `self`.
#[must_use]
#[cfg(target_os = "macos")]
pub fn process_stat(process: &str) -> Option<ProcessStat> {
    use libproc::{bsd_info::BSDInfo, proc_pid::pidinfo};
    /// `SZOMB` in `sys/proc.h`.
    const ZOMBIE: u32 = 5;
    /// With this argument the system also shows a program that has ended.
    const ALSO_ZOMBIES: u64 = 1;
    let pid = match process {
        "self" => std::process::id().try_into().ok()?,
        pid => pid.parse().ok()?,
    };
    let info = pidinfo::<BSDInfo>(pid, ALSO_ZOMBIES).ok()?;
    let whole = info.pbi_start_tvsec * 100 + info.pbi_start_tvusec / 10_000;
    let rest = info.pbi_start_tvusec % 10_000;
    // `round` of Python: a half goes to the even number.
    let is_up = rest > 5_000 || (rest == 5_000 && whole % 2 == 1);
    Some(ProcessStat {
        state: if info.pbi_status == ZOMBIE { "Z" } else { "R" }.to_owned(),
        parent: info.pbi_ppid.into(),
        start_time: whole + u64::from(is_up),
    })
}

/// `process` is a number or `self`.
#[must_use]
#[cfg(not(target_os = "macos"))]
pub fn process_stat(process: &str) -> Option<ProcessStat> {
    const FIELDS_BETWEEN: usize = 17;
    let stat = fs::read_to_string(format!("/proc/{process}/stat")).ok()?;
    // The second field is the program name in brackets, and it can hold spaces.
    let (_, fields) = stat.rsplit_once(')')?;
    let mut fields = fields.split_whitespace();
    let state = fields.next()?.to_owned();
    let parent = fields.next()?.parse().ok()?;
    let start_time = fields.nth(FIELDS_BETWEEN)?.parse().ok()?;
    Some(ProcessStat {
        state,
        parent,
        start_time,
    })
}

/// Reserve one profile inode without unlinking an active owner.
///
/// # Errors
/// The lock is unavailable, unsafe, or its owner record cannot be written.
pub fn lock(path: &Path, process: &impl Serialize) -> Result<File, OwnershipError> {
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
    if !found.is_file() || found.uid() != rustix::process::getuid().as_raw() {
        return Err(OwnershipError::UnsafeLock);
    }
    if is_open_to_others {
        if found.nlink() != 1 {
            return Err(OwnershipError::UnsafeLinks);
        }
        file.set_permissions(Permissions::from_mode(ONLY_OWNER))
            .map_err(failed)?;
    }
    Ok(file)
}

fn is_about_access(error: &OwnershipError) -> bool {
    match error {
        OwnershipError::UnsafeLock | OwnershipError::UnsafeLinks => true,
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

#[must_use]
pub fn read_record(path: &Path) -> Option<Value> {
    serde_json::from_slice(&fs::read(path).ok()?).ok()
}

/// Whether the process in a `gateway.pid` file runs. A file that cannot be read names no process.
#[must_use]
pub fn is_alive(pid_file: &Path) -> bool {
    read_record(pid_file).is_some_and(|record| is_record_of_a_running_process(&record))
}

#[must_use]
pub fn is_record_of_a_running_process(record: &Value) -> bool {
    let Some(pid) = recorded_pid(record)
        .and_then(|pid| i32::try_from(pid).ok())
        .and_then(Pid::from_raw)
    else {
        return false;
    };
    if rustix::process::test_kill_process(pid) == Err(Errno::SRCH) {
        return false;
    }
    let Some(stat) = process_stat(&pid.to_string()) else {
        return true;
    };
    // Another start time is a new process with an old number.
    let recorded = &record["start_time"];
    stat.state != "Z" && (recorded.is_null() || *recorded == stat.start_time)
}

/// The command that started a process, with one space between its words. `None` when nobody can read it.
///
/// As `_read_process_cmdline` of Hermes, it asks `ps` when the system gives no words. On macOS, only `ps` can read the
/// command of another user.
#[must_use]
pub fn command_of(pid: i64) -> Option<String> {
    let pid = u32::try_from(pid).ok()?;
    if let Some(words) = holders::words(pid) {
        return Some(words.join(" "));
    }
    let shown = Command::new("ps")
        .args(["-p", &pid.to_string(), "-o", "command="])
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&shown.stdout).trim().to_owned();
    (shown.status.success() && !text.is_empty()).then_some(text)
}

/// The number of the process in a record. Old versions of Hermes wrote only the number.
#[must_use]
pub fn recorded_pid(record: &Value) -> Option<i64> {
    record.as_i64().or_else(|| record["pid"].as_i64())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// `_get_process_start_time`, `_start_times_conflict` and `_read_process_cmdline` of Hermes give an answer on macOS too.
    #[test]
    fn a_process_has_a_start_time_and_a_command_on_each_system() {
        let mut child = Command::new("sh")
            .args(["-c", "read -r end", "a gateway"])
            .stdin(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let pid = i64::from(child.id());
        let stat = || process_stat(&pid.to_string()).unwrap();
        let started = stat().start_time;
        assert!(started >= process_stat("self").unwrap().start_time);
        assert_eq!(stat().parent, i64::from(std::process::id()));
        assert_eq!(command_of(pid).unwrap(), "sh -c read -r end a gateway");
        let runs = |start_time: Value| {
            is_record_of_a_running_process(&json!({"pid": pid, "start_time": start_time}))
        };
        assert!(runs(json!(started)) && runs(json!(null)));
        assert!(!runs(json!(started + 1)) && !runs(json!("x")));
        drop(child.stdin.take());
        while stat().state != "Z" {
            std::thread::yield_now();
        }
        assert!(!runs(json!(started)));
        child.wait().unwrap();
    }
}
