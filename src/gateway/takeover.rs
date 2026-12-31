//! Ends a gateway that runs, so that this one can take its place.
//!
//! The log lines are texts from Hermes (MIT, see test-kit/HERMES-LICENSE).

use std::{
    collections::HashMap,
    fs, thread,
    time::{Duration, Instant},
};

use chrono::Utc;
use ferrmes_channels::ScopedLockOwner;
use rustix::process::{Pid, Signal, kill_process};
use serde_json::json;

use super::{
    home::ProfileHome,
    ids::ProfileId,
    ownership::{
        ProcessStat, RunningGateway, process_stat, prove_the_gateway, replace_file, runs_a_gateway,
    },
    stopping::TAKEOVER,
};

/// How often to look if the old gateway has ended, and the time between two looks.
const AFTER_A_REQUEST: (u32, Duration) = (20, Duration::from_millis(500));
const AFTER_A_KILL: (u32, Duration) = (20, Duration::from_millis(250));
/// How long the programs that the old gateway started have to end.
const FOR_THE_CHILDREN: Duration = Duration::from_secs(5);

/// Asks the old gateway to stop, and kills it if it does not. Returns whether it is gone.
pub(super) fn end(old: &RunningGateway, home: &ProfileHome) -> bool {
    let pid = old.pid;
    tracing::info!(target: "gateway.run", "Replacing existing gateway instance (PID {pid}) with --replace.");
    end_with_note(old, home, home.id(), false)
}

/// Ends the gateway of another profile that holds the bot of this one, after `--replace`. The files of its home must
/// prove that it is this gateway. Returns whether it is gone.
pub(super) fn end_holder(owner: &ScopedLockOwner, replacer: &ProfileId) -> bool {
    let Some(home) = ProfileHome::existing(&owner.home) else {
        return false;
    };
    let old = RunningGateway {
        pid: owner.pid.into(),
        start_time: Some(owner.start_time),
        gives_way: false,
    };
    // The lock, the process file and the process must all name the same start. Else a new process has the number.
    let is_proven = owner.pid != std::process::id()
        && old.is_the_same()
        && runs_a_gateway(old.pid)
        && prove_the_gateway(old.pid, &home).is_ok();
    is_proven && end_with_note(&old, &home, replacer, true)
}

/// `needs_note`: without the note, the service manager of the other profile starts it again, and the two take the bot
/// from each other without end.
fn end_with_note(
    old: &RunningGateway,
    home: &ProfileHome,
    replacer: &ProfileId,
    needs_note: bool,
) -> bool {
    let pid = old.pid;
    let note = home.path().join(TAKEOVER);
    // With the note, the old gateway ends without an error. A service manager then does not start it again.
    let written = replace_file(&note, |file| {
        let note = json!({
            "target_pid": pid,
            "target_start_time": old.start_time,
            "target_hermes_home": home.id(),
            "replacer_pid": std::process::id(),
            "replacer_hermes_home": replacer,
            "written_at": Utc::now().to_rfc3339(),
        });
        Ok(serde_json::to_writer(file, &note)?)
    });
    if let Err(error) = written {
        tracing::debug!(target: "gateway.run", "Could not write takeover marker: {error}");
        if needs_note {
            return false;
        }
    }
    // Nobody can find them after the end of the old gateway.
    let children = Child::all_of(pid);
    let is_gone = end_process(old);
    // An old gateway that was killed did not take its note.
    fs::remove_file(note).ok();
    if is_gone {
        end_children(children, pid);
    }
    is_gone
}

/// A program that the old gateway started, or that such a program started.
struct Child {
    pid: i32,
    start_time: u64,
}

impl Child {
    fn all_of(gateway: i64) -> Vec<Self> {
        let mut children: HashMap<i64, Vec<Self>> = HashMap::new();
        for process in fs::read_dir("/proc").into_iter().flatten().flatten() {
            let name = process.file_name();
            let Some(pid) = name.to_str().and_then(|name| name.parse().ok()) else {
                continue;
            };
            if let Some(ProcessStat {
                parent, start_time, ..
            }) = process_stat(&format!("{pid}"))
            {
                children
                    .entry(parent)
                    .or_default()
                    .push(Self { pid, start_time });
            }
        }
        let mut found = children.remove(&gateway).unwrap_or_default();
        let mut next = 0;
        while let Some(child) = found.get(next) {
            let more = children.remove(&child.pid.into());
            found.extend(more.unwrap_or_default());
            next += 1;
        }
        found
    }

    /// Its number can belong to a new process.
    fn stat(&self) -> Option<ProcessStat> {
        process_stat(&self.pid.to_string())
            .filter(|now| now.start_time == self.start_time && now.state != "Z")
    }

    fn send(&self, signal: Signal) {
        if let Some(pid) = Pid::from_raw(self.pid) {
            // The next look shows if this worked.
            kill_process(pid, signal).ok();
        }
    }
}

/// Ends the programs that the old gateway left behind.
fn end_children(mut children: Vec<Child>, gateway: i64) {
    children.retain(|child| child.stat().is_some_and(|now| now.parent != gateway));
    let count = children.len();
    if count == 0 {
        return;
    }
    for child in &children {
        child.send(Signal::TERM);
    }
    let end = Instant::now() + FOR_THE_CHILDREN;
    loop {
        children.retain(|child| child.stat().is_some());
        if children.is_empty() || Instant::now() >= end {
            break;
        }
        thread::sleep(Duration::from_millis(50));
    }
    for child in &children {
        child.send(Signal::KILL);
    }
    tracing::info!(
        target: "gateway.status",
        "Reaped {count} orphaned child process(es) of replaced gateway PID {gateway}."
    );
}

fn end_process(old: &RunningGateway) -> bool {
    let pid = old.pid;
    let Some(process) = i32::try_from(pid).ok().and_then(Pid::from_raw) else {
        return false;
    };
    let has_ended = |(looks, pause): (u32, Duration)| {
        (0..looks).any(|_| {
            let is_gone = !old.is_alive();
            if !is_gone {
                thread::sleep(pause);
            }
            is_gone
        })
    };
    match kill_process(process, Signal::TERM) {
        Err(rustix::io::Errno::SRCH) => return true,
        Err(_) => {
            tracing::error!(target: "gateway.run", "Permission denied killing PID {pid}. Cannot replace.");
            return false;
        }
        Ok(()) => {}
    }
    if has_ended(AFTER_A_REQUEST) {
        return true;
    }
    tracing::warn!(target: "gateway.run", "Old gateway (PID {pid}) did not exit after SIGTERM, sending SIGKILL.");
    // The old one can have ended since the last look, and then a new process can have its number.
    if old.is_the_same() {
        // The next looks show if this worked.
        kill_process(process, Signal::KILL).ok();
    }
    if has_ended(AFTER_A_KILL) {
        return true;
    }
    tracing::error!(
        target: "gateway.run",
        "Old gateway (PID {pid}) still appears alive after SIGKILL; aborting replacement to avoid a duplicate gateway."
    );
    false
}
