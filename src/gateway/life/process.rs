//! What Linux says about a process.
//!
//! The number of a process that ended can come back for another one. The time of its start tells them apart.

use std::{fs, path::Path};

use crate::gateway::rules::Rule;

pub(super) const RULES: &[Rule] = &[
    Rule::plain("gateway.status:_pid_exists", &[], |call| {
        Some(exists(call.get("pid")?).into())
    })
    .alone(),
    Rule::plain("gateway.status:_get_process_start_time", &[], |call| {
        start(call.get("pid")?).map(Into::into)
    })
    .alone(),
    Rule::plain("gateway.status:get_process_start_time", &[], |call| {
        start(call.get("pid")?).map(Into::into)
    })
    .alone(),
];

/// The part of `/proc/<pid>/stat` after the name, which can have spaces and brackets.
fn stat(pid: i64) -> Option<String> {
    let line = fs::read(format!("/proc/{pid}/stat")).ok()?;
    let end = line.iter().rposition(|byte| *byte == b')')?;
    String::from_utf8(line[end + 1..].to_vec()).ok()
}

/// Whether the process works. One that ended and waits for its parent does not.
pub(super) fn exists(pid: i64) -> bool {
    stat(pid).is_some_and(|stat| !stat.trim_start().starts_with('Z'))
}

/// Whether a signal or a debugger stopped the process for a time.
pub(super) fn is_stopped(pid: i64) -> bool {
    stat(pid).is_some_and(|stat| stat.trim_start().starts_with(['T', 't']))
}

/// The time of the start, in parts of a second since the start of the computer.
pub(super) fn start(pid: i64) -> Option<u64> {
    stat(pid)?.split_whitespace().nth(19)?.parse().ok()
}

/// The time of the start, in seconds since 1970. It is `create_time()` of psutil.
pub(super) fn birth(pid: i64) -> Option<f64> {
    let computer = fs::read_to_string("/proc/stat").ok()?;
    let boot = computer
        .lines()
        .find_map(|line| line.strip_prefix("btime "))?;
    #[expect(clippy::cast_precision_loss, reason = "both numbers are small")]
    let since_boot = start(pid)? as f64 / rustix::param::clock_ticks_per_second() as f64;
    Some(since_boot + boot.trim().parse::<f64>().ok()?)
}

/// The space of numbers that this process is in. Two containers have different ones.
pub(super) fn namespace() -> Option<String> {
    let link = fs::read_link("/proc/self/ns/pid").ok()?;
    let (_, number) = link.to_str()?.split_once('[')?;
    number.strip_suffix(']').map(str::to_owned)
}

pub(super) fn boot_id() -> Option<String> {
    let id = fs::read_to_string("/proc/sys/kernel/random/boot_id").ok()?;
    Some(id.trim().to_owned()).filter(|id| !id.is_empty())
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
