//! The profile lock held by the gateway or exclusive storage maintenance.
//! Behavior and diagnostics from Hermes v1.0.8 (MIT, see test-kit/HERMES-LICENSE).

use crate::{hermes_format::show_path, holders};
use rustix::{
    fs::{OFlags, fcntl_setfl},
    io::Errno,
    process::Pid,
};
use serde::Serialize;
use serde_json::Value;
use std::{
    fs::{self, File, Metadata, OpenOptions, Permissions, TryLockError},
    io::{self, Read, Seek},
    os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    process::{Child, Command, ExitStatus, Stdio},
    thread,
    time::{Duration, Instant},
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
    #[cfg(target_os = "macos")]
    created: f64,
}

impl ProcessStat {
    /// When the process started, in seconds from 1970, as `process_birth` of Hermes says it.
    #[must_use]
    #[cfg(target_os = "macos")]
    pub fn created(&self) -> Option<f64> {
        Some(self.created)
    }

    /// When the process started, in seconds from 1970, as `process_birth` of Hermes says it.
    #[must_use]
    #[cfg(not(target_os = "macos"))]
    #[expect(
        clippy::cast_precision_loss,
        reason = "the ticks of thousands of years fit in the 53 bits"
    )]
    pub fn created(&self) -> Option<f64> {
        let ticks_per_second = rustix::param::clock_ticks_per_second();
        Some(self.start_time as f64 / ticks_per_second as f64 + boot_time()?)
    }
}

/// When the computer started, in seconds from 1970.
#[must_use]
#[cfg(target_os = "macos")]
pub fn boot_time() -> Option<f64> {
    use rustix::time::{ClockId, clock_gettime};
    let now = std::time::UNIX_EPOCH.elapsed().ok()?;
    // This clock counts from the start of the computer, also while it sleeps.
    let since_boot = clock_gettime(ClockId::Monotonic);
    let since_boot = Duration::new(
        since_boot.tv_sec.try_into().ok()?,
        since_boot.tv_nsec.try_into().ok()?,
    );
    Some(now.checked_sub(since_boot)?.as_secs_f64())
}

/// When the computer started, in seconds from 1970.
#[must_use]
#[cfg(not(target_os = "macos"))]
pub fn boot_time() -> Option<f64> {
    let stat = fs::read_to_string("/proc/stat").ok()?;
    stat.lines()
        .find_map(|line| line.strip_prefix("btime "))?
        .trim()
        .parse()
        .ok()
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
        created: (Duration::from_secs(info.pbi_start_tvsec)
            + Duration::from_micros(info.pbi_start_tvusec))
        .as_secs_f64(),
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
/// As `_read_process_cmdline` of Hermes, it asks `ps` when the system gives no words, and waits for five seconds at most. On
/// macOS, only `ps` can read the command of another user.
#[must_use]
pub fn command_of(pid: i64) -> Option<String> {
    const LONGEST_ANSWER: Duration = Duration::from_secs(5);
    let pid = u32::try_from(pid).ok()?;
    if let Some(words) = holders::words(pid) {
        return Some(words.join(" "));
    }
    let mut ps = Command::new("ps");
    ps.args(["-p", &pid.to_string(), "-o", "command="]);
    answer_of(&mut ps, LONGEST_ANSWER).filter(|text| !text.is_empty())
}

/// What a program says until it ends. `None` when it fails or needs more time than `limit`, and then it is killed. As in
/// Hermes, it needs no file, so it also works where nobody can make one.
fn answer_of(program: &mut Command, limit: Duration) -> Option<String> {
    let (answer, input) = io::pipe().ok()?;
    fcntl_setfl(&answer, OFlags::NONBLOCK).ok()?;
    let mut child = program.stdout(input).stderr(Stdio::null()).spawn().ok()?;
    let ended = read_until_the_end(&mut child, answer, limit);
    if ended.is_none() {
        child.kill().ok();
        child.wait().ok();
    }
    let (status, text) = ended?;
    let text = String::from_utf8_lossy(&text).trim().to_owned();
    status.success().then_some(text)
}

/// `answer` must not block. `None` when the program does not end in time.
fn read_until_the_end(
    child: &mut Child,
    mut answer: impl Read,
    limit: Duration,
) -> Option<(ExitStatus, Vec<u8>)> {
    const LOOK_AGAIN: Duration = Duration::from_millis(5);
    let start = Instant::now();
    let mut text = Vec::new();
    let mut part = [0; 8192];
    // One read for each look at the clock, because a program that always writes never leaves the pipe empty.
    while start.elapsed() < limit {
        // This look comes before the read, so an empty pipe after the end of the program means that all words are here.
        let end = child.try_wait().ok()?;
        match answer.read(&mut part) {
            Ok(length @ 1..) => text.extend_from_slice(&part[..length]),
            Err(error) if error.kind() != io::ErrorKind::WouldBlock => return None,
            _ => match end {
                Some(status) => return Some((status, text)),
                None => thread::sleep(LOOK_AGAIN),
            },
        }
    }
    None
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
            .args(["-c", "echo; read -r end", "a gateway"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        // `spawn` can return a moment before the system knows the new command. The line comes after that.
        let mut line = [0];
        let output = child.stdout.as_mut().unwrap();
        output.read_exact(&mut line).unwrap();
        let pid = i64::from(child.id());
        let stat = || process_stat(&pid.to_string()).unwrap();
        let started = stat().start_time;
        assert!(started >= process_stat("self").unwrap().start_time);
        assert_eq!(stat().parent, i64::from(std::process::id()));
        assert_eq!(
            command_of(pid).unwrap(),
            "sh -c echo; read -r end a gateway"
        );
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

    /// `createTime` in the record of a gateway is `process_birth` of Hermes: seconds from 1970, on each system. The clock of
    /// this test gives the expected time.
    #[test]
    fn a_process_was_created_when_the_clock_says_so() {
        /// As exact as Hermes compares it: Linux knows the start of the computer only in whole seconds.
        const DRIFT: f64 = 2.0;
        let now = || std::time::UNIX_EPOCH.elapsed().unwrap().as_secs_f64();
        let before = now();
        let mut child = Command::new("sh")
            .args(["-c", "read -r end"])
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        let stat = process_stat(&child.id().to_string()).unwrap();
        let created = stat.created().unwrap();
        assert!(
            before - DRIFT < created && created < now() + DRIFT,
            "{created} {before}"
        );
        assert!(boot_time().unwrap() < created);
        child.wait().unwrap();
    }

    /// `subprocess.run(..., timeout=5)` in `_read_process_cmdline` of Hermes.
    #[test]
    fn a_program_that_does_not_answer_is_not_waited_for() {
        let start = Instant::now();
        let mut slow = Command::new("sleep");
        assert_eq!(answer_of(slow.arg("60"), Duration::from_millis(50)), None);
        assert!(start.elapsed() < Duration::from_secs(30));
        let says = |script: &str| {
            answer_of(
                Command::new("sh").args(["-c", script]),
                Duration::from_secs(30),
            )
        };
        assert_eq!(says("echo ' a command '"), Some("a command".to_owned()));
        assert_eq!(says("echo a command; exit 1"), None);
    }

    /// `subprocess.run(..., timeout=5)` in `_read_process_cmdline` of Hermes looks at the clock after each part that it reads.
    #[test]
    fn a_program_that_always_writes_is_not_waited_for() {
        const LIMIT: Duration = Duration::from_millis(50);
        /// Long enough for a computer with much work.
        const MUCH_TOO_LATE: Duration = Duration::from_secs(10);
        /// Has the next word each time. A real pipe is empty for a moment now and then, so it hides a read without an end.
        struct AlwaysWrites(Instant);
        impl Read for AlwaysWrites {
            fn read(&mut self, part: &mut [u8]) -> io::Result<usize> {
                assert!(
                    self.0.elapsed() < MUCH_TOO_LATE,
                    "nobody looks at the clock"
                );
                thread::sleep(Duration::from_millis(1));
                part[0] = b'x';
                Ok(1)
            }
        }
        let mut child = Command::new("sleep").arg("60").spawn().unwrap();
        let ended = read_until_the_end(&mut child, AlwaysWrites(Instant::now()), LIMIT);
        child.kill().unwrap();
        child.wait().unwrap();
        assert_eq!(ended, None);
    }

    /// `subprocess.run(..., capture_output=True)` in `_read_process_cmdline` of Hermes reads from a pipe. So it needs no
    /// folder for temporary files, and a command can be longer than what fits into the pipe.
    #[test]
    fn the_answer_of_a_program_needs_no_file() {
        const NO_FOLDER: &str = "/dev/null";
        const LONGER_THAN_A_PIPE: usize = 300_000;
        if std::env::temp_dir() != Path::new(NO_FOLDER) {
            let test = "profile_lock::tests::the_answer_of_a_program_needs_no_file";
            let mut again = crate::testing::this_program(test);
            assert!(again.env("TMPDIR", NO_FOLDER).status().unwrap().success());
            return;
        }
        assert!(tempfile::tempfile().is_err());
        let script = format!("head -c {LONGER_THAN_A_PIPE} /dev/zero | tr '\\0' x");
        let mut long = Command::new("sh");
        let answer = answer_of(long.args(["-c", &script]), Duration::from_secs(30));
        assert_eq!(answer.unwrap(), "x".repeat(LONGER_THAN_A_PIPE));
    }
}
