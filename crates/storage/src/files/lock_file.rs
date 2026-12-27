//! Locks between programs: a file beside the database that one program at a time holds.

use std::{
    fs::{self, File, OpenOptions, TryLockError},
    io::{self, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

use ferrmes_types::Timestamp;
use rustix::{
    io::Errno,
    process::{Pid, test_kill_process},
};
use serde::Serialize;
use serde_json::Value;
use tracing::warn;

use crate::hermes_format::{LOG, os_error, python_json, show_path};

use super::FileId;

/// A lock that this program has. It ends with this value, or with the program.
#[derive(Debug)]
pub(crate) struct FileLock {
    file: File,
    /// The file has a text about its owner.
    has_owner: bool,
}

impl Drop for FileLock {
    fn drop(&mut self) {
        if self.has_owner {
            // A text that stays means that its program ended without this step.
            rewrite(&mut self.file, b"").ok();
        }
        self.file.unlock().ok();
    }
}

fn open(path: &Path) -> io::Result<File> {
    OpenOptions::new()
        .read(true)
        .append(true)
        .create(true)
        .open(path)
}

/// Tries for some time to get the lock. The error is only for a lock file that nobody can open.
pub(crate) fn try_for(
    path: &Path,
    wait: Duration,
    pause: Duration,
) -> io::Result<Option<FileLock>> {
    let file = open(path)?;
    let deadline = Instant::now() + wait;
    while file.try_lock().is_err() {
        if Instant::now() >= deadline {
            return Ok(None);
        }
        thread::sleep(pause);
    }
    Ok(Some(FileLock {
        file,
        has_owner: false,
    }))
}

/// The program that has a lock, as its file says it. A program of Hermes in another container has other numbers for its
/// processes, so the text has the number of the container too.
#[derive(Serialize)]
struct Owner {
    // In the order of the alphabet, as in the files of Hermes.
    acquired_at: f64,
    pid: u32,
    pidns: Option<String>,
    start_ticks: Option<u64>,
}

/// Why this program does not have a lock.
#[derive(Debug)]
pub(crate) enum NoLock {
    /// Another program has it. The text says which one.
    Busy(String),
    /// Nobody can open the lock file, for example on a full disk.
    CannotOpen(io::Error),
    /// The log says the reason already.
    Failed,
}

/// Gets a lock and writes into its file which program has it.
///
/// A program that started another one can end while the other one still has its open files. Then the system keeps the
/// lock, and nobody can end it. If the program in the text is gone for sure, this makes a new lock file.
pub(crate) fn try_as_owner(
    path: &Path,
    description: &str,
    wait: Duration,
) -> Result<FileLock, NoLock> {
    const PAUSE: Duration = Duration::from_millis(100);
    const WAIT_AFTER_BREAK: Duration = Duration::from_secs(5);
    let shown = show_path(path);
    let mut file = open(path).map_err(NoLock::CannotOpen)?;
    let mut deadline = Instant::now() + wait;
    let mut is_broken = false;
    loop {
        match file.try_lock() {
            Ok(()) => {}
            Err(error) if is_of_other_owner(&error) && Instant::now() < deadline => {
                thread::sleep(PAUSE);
                continue;
            }
            Err(error) if is_of_other_owner(&error) => {
                let owner = read_owner(&mut file);
                let gone = owner.as_ref().filter(|owner| is_gone(owner));
                let Some(gone) = gone.filter(|_| !is_broken) else {
                    return Err(NoLock::Busy(describe(owner.as_ref())));
                };
                warn!(
                    target: LOG,
                    "{description} {shown} is held by an orphaned file descriptor (recorded holder pid {} is dead — a \
                     forked child inherited the lock fd); breaking the stale lock and retaking it on a fresh file.",
                    gone["pid"],
                );
                let fresh = fs::remove_file(path).and_then(|()| open(path));
                file = match fresh {
                    Ok(file) => file,
                    Err(error) => {
                        let error = os_error(&error, &[path]);
                        warn!(target: LOG, "Could not break stale {description} {shown} ({error}) — deferring.");
                        return Err(NoLock::Busy(describe(owner.as_ref())));
                    }
                };
                is_broken = true;
                deadline = Instant::now() + WAIT_AFTER_BREAK;
                continue;
            }
            Err(error) => {
                let error = os_error(&error.into(), &[]);
                warn!(
                    target: LOG,
                    "Could not acquire {description} {shown} ({error}) — deferring rather than waiting out the {}s \
                     holder timeout on a non-contention error.",
                    wait.as_secs(),
                );
                return Err(NoLock::Failed);
            }
        }
        // Another program can have made a new lock file while this one waited for the old one.
        let is_current = file
            .metadata()
            .is_ok_and(|metadata| FileId::read(path).ok() == Some((&metadata).into()));
        if is_current {
            write_owner(&mut file);
            return Ok(FileLock {
                file,
                has_owner: true,
            });
        }
        file = open(path).map_err(|_| NoLock::Busy(describe(None)))?;
        if Instant::now() >= deadline {
            return Err(NoLock::Busy(describe(read_owner(&mut file).as_ref())));
        }
    }
}

/// Whether somebody else has the lock. Another error does not go away with time.
fn is_of_other_owner(error: &TryLockError) -> bool {
    match error {
        TryLockError::WouldBlock => true,
        TryLockError::Error(error) => [Errno::AGAIN, Errno::ACCESS, Errno::DEADLK]
            .iter()
            .any(|number| error.raw_os_error() == Some(number.raw_os_error())),
    }
}

/// The lock works without the text, so a fault here is no error.
fn write_owner(file: &mut File) {
    let pid = std::process::id();
    let owner = Owner {
        acquired_at: Timestamp::now().as_secs_f64(),
        pid,
        pidns: own_container().ok().flatten(),
        start_ticks: start_ticks(pid),
    };
    rewrite(file, python_json(&owner).as_bytes()).ok();
}

fn rewrite(file: &mut File, text: &[u8]) -> io::Result<()> {
    file.set_len(0)?;
    file.write_all(text)
}

/// Hermes can have written the text, or somebody else, so each value can have another type.
fn read_owner(file: &mut File) -> Option<Value> {
    let mut text = Vec::new();
    file.seek(SeekFrom::Start(0)).ok()?;
    file.take(4096).read_to_end(&mut text).ok()?;
    let owner: Value = serde_json::from_str(&String::from_utf8_lossy(&text)).ok()?;
    owner.is_object().then_some(owner)
}

fn describe(owner: Option<&Value>) -> String {
    let Some((owner, pid)) = owner.and_then(|owner| Some((owner, owner.get("pid")?))) else {
        return "unknown (no holder record; pre-fix writer or non-Hermes)".to_owned();
    };
    let since = owner.get("acquired_at").and_then(Value::as_f64);
    let age = since.map_or_else(String::new, |since| {
        let now = Timestamp::now().as_secs_f64();
        format!(", acquired {:.0}s ago", now - since)
    });
    format!("pid {pid}{age}")
}

/// Whether the program is gone for sure. A new program can have the same number, but then it started at another time.
fn is_gone(owner: &Value) -> bool {
    let number = owner.get("pid").and_then(Value::as_i64);
    let container = owner.get("pidns").filter(|container| !container.is_null());
    let is_same_container = match (container, own_container()) {
        // Some systems have no containers of this kind.
        (None, _) | (Some(_), Ok(None)) => true,
        (Some(container), Ok(Some(own))) => container.as_str() == Some(&own),
        (Some(_), Err(_)) => false,
    };
    let Some(pid) = number.and_then(to_pid).filter(|_| is_same_container) else {
        return false;
    };
    match test_kill_process(pid) {
        Err(Errno::SRCH) => true,
        Err(_) => false,
        Ok(()) => {
            let then = owner.get("start_ticks").and_then(Value::as_u64);
            let now = u32::try_from(pid.as_raw_nonzero().get())
                .ok()
                .and_then(start_ticks);
            then.zip(now).is_some_and(|(then, now)| then != now)
        }
    }
}

fn to_pid(number: i64) -> Option<Pid> {
    let number = i32::try_from(number).ok().filter(|number| *number > 0)?;
    Pid::from_raw(number)
}

/// Whether the program that has a row in the database is gone for sure. The row has a text such as
/// `pid=123:pidns=456:turn=1`, and it ends at a time of its own. So a text without a container is no proof.
pub(crate) fn is_holder_gone(holder: &str) -> bool {
    let value = |name: &str| {
        let mut parts = holder.split(':').filter_map(|part| part.strip_prefix(name));
        parts.find(|value| !value.is_empty() && value.chars().all(|digit| digit.is_ascii_digit()))
    };
    let is_same_container = match own_container() {
        Ok(None) => true,
        Ok(own) => own.as_deref() == value("pidns="),
        Err(_) => false,
    };
    let pid = value("pid=")
        .and_then(|pid| pid.parse().ok())
        .and_then(to_pid);
    is_same_container && pid.is_some_and(|pid| test_kill_process(pid) == Err(Errno::SRCH))
}

/// The number that the system gives to a container for its processes.
fn own_container() -> io::Result<Option<String>> {
    if !cfg!(target_os = "linux") {
        return Ok(None);
    }
    let link = PathBuf::from("/proc/self/ns/pid").read_link()?;
    let link = link.to_string_lossy();
    let number = link
        .split_once('[')
        .and_then(|(_, rest)| rest.split_once(']'))
        .map(|(number, _)| number.to_owned());
    number
        .map(Some)
        .ok_or_else(|| io::ErrorKind::InvalidData.into())
}

/// When a process started, in the time of the system. Only Linux says it.
pub(crate) fn start_ticks(pid: u32) -> Option<u64> {
    #[cfg(target_os = "linux")]
    {
        let process = procfs::process::Process::new(i32::try_from(pid).ok()?);
        Some(process.ok()?.stat().ok()?.starttime)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = pid;
        None
    }
}

#[cfg(test)]
mod tests {
    use std::process::Command;

    use serde_json::json;

    use super::*;

    const NO_TIME: Duration = Duration::ZERO;

    #[test]
    fn a_lock_waits_for_its_owner() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("lock");
        let first = try_as_owner(&path, "lock", NO_TIME).unwrap();
        let of_first: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(of_first["pid"], std::process::id());
        let age = Timestamp::now().as_secs_f64() - of_first["acquired_at"].as_f64().unwrap();
        assert!((0.0..60.0).contains(&age), "{age}");
        assert!(matches!(
            try_as_owner(&path, "lock", NO_TIME),
            Err(NoLock::Busy(_))
        ));
        thread::scope(|scope| {
            let second = scope.spawn(|| try_as_owner(&path, "lock", Duration::from_mins(1)));
            thread::sleep(Duration::from_millis(250));
            drop(first);
            assert!(second.join().unwrap().is_ok());
        });
        assert_eq!(fs::read_to_string(&path).unwrap(), "");
    }

    #[test]
    fn a_lock_on_a_file_that_somebody_replaced_does_not_count() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("lock");
        let old = open(&path).unwrap();
        old.lock().unwrap();
        let lock = thread::scope(|scope| {
            let lock = scope.spawn(|| try_as_owner(&path, "lock", Duration::from_mins(1)));
            thread::sleep(Duration::from_millis(250));
            fs::remove_file(&path).unwrap();
            fs::write(&path, "").unwrap();
            old.unlock().unwrap();
            lock.join().unwrap().unwrap()
        });
        let locked: FileId = (&lock.file.metadata().unwrap()).into();
        assert_eq!(FileId::read(&path).unwrap(), locked);
    }

    #[test]
    fn a_lock_without_an_owner_can_wait_too() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("lock");
        let pause = Duration::from_millis(10);
        let first = try_for(&path, NO_TIME, pause).unwrap().unwrap();
        assert!(try_for(&path, NO_TIME, pause).unwrap().is_none());
        thread::scope(|scope| {
            let second = scope.spawn(|| try_for(&path, Duration::from_mins(1), pause));
            thread::sleep(Duration::from_millis(100));
            drop(first);
            assert!(second.join().unwrap().unwrap().is_some());
        });
        assert!(try_for(home.path(), NO_TIME, pause).is_err());
    }

    /// The rules are those of `_lock_holder_provably_dead` in Hermes.
    #[test]
    fn a_program_is_gone_only_if_that_is_certain() {
        let own = std::process::id();
        let start = start_ticks(own);
        assert_eq!(start.is_some(), cfg!(target_os = "linux"));
        #[cfg(target_os = "linux")]
        {
            // Hermes reads this number too. With a wrong one, it takes the lock away from a program that lives.
            let line = fs::read_to_string("/proc/self/stat").unwrap();
            let (_, fields) = line.rsplit_once(") ").unwrap();
            assert_eq!(
                fields.split(' ').nth(19),
                start.map(|start| start.to_string()).as_deref()
            );
        }
        let mut ended = Command::new("true").spawn().unwrap();
        ended.wait().unwrap();
        let other_start = start.map(|start| start + 1);
        for (owner, expected) in [
            (json!({"pid": ended.id()}), true),
            (json!({"pid": own}), false),
            (json!({"pid": own, "start_ticks": start}), false),
            (
                json!({"pid": own, "start_ticks": other_start}),
                start.is_some(),
            ),
            (json!({"pid": own, "start_ticks": "1"}), false),
            // Another user owns it, or this program is root.
            (json!({"pid": 1}), false),
            (json!({"pid": 0}), false),
            (json!({"pid": -1}), false),
            (json!({"pid": 1_i64 << 40}), false),
            (json!({"pid": null}), false),
            (json!({}), false),
        ] {
            assert_eq!(is_gone(&owner), expected, "{owner}");
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_program_of_another_container_has_other_numbers() {
        let mut ended = Command::new("true").spawn().unwrap();
        ended.wait().unwrap();
        let own = own_container().unwrap();
        assert!(
            own.as_ref()
                .is_some_and(|number| number.parse::<u64>().is_ok())
        );
        assert!(is_gone(&json!({"pid": ended.id(), "pidns": own})));
        assert!(!is_gone(&json!({"pid": ended.id(), "pidns": "1"})));
    }

    /// The rules are those of `holder_process_is_dead` in Hermes.
    #[test]
    fn the_holder_of_a_row_is_gone_only_if_that_is_certain() {
        let mut ended = Command::new("true").spawn().unwrap();
        ended.wait().unwrap();
        let (gone, own) = (ended.id(), std::process::id());
        let container = own_container().unwrap();
        let here = container.map_or_else(String::new, |container| format!(":pidns={container}"));
        for (holder, expected) in [
            (format!("pid={gone}{here}:turn=1"), true),
            (format!("turn=1:pid={gone}{here}"), true),
            (format!("pid={own}{here}:turn=1"), false),
            (format!("pid=1{here}"), false),
            (format!("pid=0{here}"), false),
            (format!("pid=99999999999999999999{here}"), false),
            (format!("pid={gone}x{here}"), false),
            (format!("pid={own}x:pid={gone}{here}"), true),
            (format!("mypid={gone}{here}"), false),
            // Without the number of its container, the text is a proof only where containers do not exist.
            (format!("pid={gone}:turn=1"), here.is_empty()),
            (format!("pid={gone}:pidns=1:turn=1"), here.is_empty()),
            ("turn=1".to_owned(), false),
            (here.clone(), false),
            (String::new(), false),
        ] {
            assert_eq!(is_holder_gone(&holder), expected, "{holder}");
        }
    }

    /// The table of `test_is_advisory_lock_contention_table` in Hermes.
    #[test]
    fn only_some_errors_mean_that_somebody_has_the_lock() {
        assert!(is_of_other_owner(&TryLockError::WouldBlock));
        for (number, expected) in [
            (Errno::AGAIN, true),
            (Errno::ACCESS, true),
            (Errno::DEADLK, true),
            (Errno::STALE, false),
            (Errno::IO, false),
            (Errno::NOTSUP, false),
            (Errno::NOLCK, false),
        ] {
            let error = TryLockError::Error(number.into());
            assert_eq!(is_of_other_owner(&error), expected, "{number}");
        }
    }

    #[test]
    fn the_text_about_an_owner_says_since_when() {
        let earlier = Timestamp::now().as_secs_f64() - 90.0;
        assert_eq!(
            describe(Some(&json!({"pid": 7, "acquired_at": earlier}))),
            "pid 7, acquired 90s ago"
        );
        assert_eq!(describe(Some(&json!({"pid": 7}))), "pid 7");
        let unknown = "unknown (no holder record; pre-fix writer or non-Hermes)";
        assert_eq!(describe(Some(&json!({}))), unknown);
        assert_eq!(describe(None), unknown);
    }
}
