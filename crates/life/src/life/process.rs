//! What Linux says about a process.
//!
//! The number of a process that ended can come back for another one. The time of its start tells them apart.

use std::{ffi::OsStr, fs, path::Path};

use procfs::process::{Process, Stat};

use crate::rules::Rule;

pub(super) const RULES: &[Rule] = &[
    Rule::plain("gateway.status:_pid_exists", &[], |call| {
        Some(exists(call.get("pid")?).into())
    })
    .alone(),
    Rule::plain("gateway.status:_get_process_start_time", &[], |call| {
        // `None` is an answer too: there is no such process.
        Some(start(call.get("pid")?).into())
    })
    .alone(),
    Rule::plain("gateway.status:get_process_start_time", &[], |call| {
        // `None` is an answer too: there is no such process.
        Some(start(call.get("pid")?).into())
    })
    .alone(),
];

fn stat(pid: i64) -> Option<Stat> {
    Process::new(i32::try_from(pid).ok()?).ok()?.stat().ok()
}

/// Whether the process works. One that ended and waits for its parent does not.
pub(super) fn exists(pid: i64) -> bool {
    stat(pid).is_some_and(|stat| stat.state != 'Z')
}

/// Whether a signal or a debugger stopped the process for a time.
pub(super) fn is_stopped(pid: i64) -> bool {
    stat(pid).is_some_and(|stat| matches!(stat.state, 'T' | 't'))
}

/// The time of the start, in parts of a second since the start of the computer.
pub(super) fn start(pid: i64) -> Option<u64> {
    stat(pid).map(|stat| stat.starttime)
}

/// The time of the start, in seconds since 1970. It is `create_time()` of psutil.
#[expect(clippy::cast_precision_loss, reason = "all of these numbers are small")]
pub(super) fn birth(pid: i64) -> Option<f64> {
    let since_boot = start(pid)? as f64 / procfs::ticks_per_second() as f64;
    Some(since_boot + procfs::boot_time_secs().ok()? as f64)
}

/// The space of numbers that this process is in. Two containers have different ones.
pub(super) fn namespace() -> Option<String> {
    let all = Process::myself().ok()?.namespaces().ok()?;
    Some(all.0.get(OsStr::new("pid"))?.identifier.to_string())
}

pub(super) fn boot_id() -> Option<String> {
    let id = procfs::sys::kernel::random::boot_id().ok()?;
    Some(id.trim().to_owned()).filter(|id| !id.is_empty())
}

/// The memory of the process, in KiB.
pub(super) fn memory(pid: i64) -> Option<u64> {
    Process::new(i32::try_from(pid).ok()?)
        .ok()?
        .status()
        .ok()?
        .vmrss
}

/// The numbers of a file with lines such as `VmRSS:  1234 kB` or `oom_kill 0`. It is
/// `gateway.lifecycle_ledger:_proc_fields` of Hermes.
pub(super) fn numbers<const COUNT: usize>(
    path: &Path,
    wanted: [&str; COUNT],
) -> [Option<u64>; COUNT] {
    let text = fs::read_to_string(path).unwrap_or_default();
    wanted.map(|wanted| {
        text.lines().find_map(|line| {
            let (name, value) = line.split_once([':', ' '])?;
            (name == wanted).then(|| value.split_whitespace().next()?.parse().ok())?
        })
    })
}
