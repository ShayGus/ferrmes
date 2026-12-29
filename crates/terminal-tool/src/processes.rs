//! A running shell and all programs that it started.
//!
//! The rules of the stop are copied from `terminal_backends/local.py` of Hermes Agent v1.0.8 (MIT, see
//! `test-kit/HERMES-LICENSE`).

use std::io;
use std::os::unix::process::ExitStatusExt as _;
use std::process::ExitStatus;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use process_wrap::std::{ChildWrapper, CommandWrap, ProcessSession};
use rustix::io::Errno;
use rustix::process::{
    Pid, Signal, getpgid, kill_process, kill_process_group, test_kill_process_group,
};
use sysinfo::{ProcessRefreshKind, ProcessStatus, ProcessesToUpdate, System};

/// How long a command in the foreground has to end by itself after the first signal.
const GRACE: Duration = Duration::from_secs(1);
/// How long the stop waits after the signal that no program can refuse.
const KILL_WAIT: Duration = Duration::from_secs(2);
const PAUSE: Duration = Duration::from_millis(50);
/// Two readings of the start of one program can differ by this many seconds.
const START_DRIFT: u64 = 2;

/// A program that the shell started, at the time of the stop.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Descendant {
    pid: Pid,
    started: u64,
}

/// A shell in its own session. Its process group has the number of the shell.
#[derive(Debug)]
pub(crate) struct Running {
    child: Box<dyn ChildWrapper>,
    pid: Pid,
    /// When the shell started. The system can give the number of an ended program to another one.
    started: Option<u64>,
    status: Option<ExitStatus>,
    has_ended: Arc<AtomicBool>,
}

impl Running {
    /// Starts the command as the leader of a new session, so one signal reaches everything that it starts.
    pub(crate) fn start(command: std::process::Command) -> io::Result<Self> {
        let mut command = CommandWrap::from(command);
        command.wrap(ProcessSession);
        // The wrapper of the library waits for the whole group. A command ends with its shell, also when a program that
        // it left in the background goes on.
        let child = command.spawn()?.into_inner();
        Self::from_child(child)
    }

    pub(crate) fn from_child(child: Box<dyn ChildWrapper>) -> io::Result<Self> {
        let pid = i32::try_from(child.id())
            .ok()
            .and_then(Pid::from_raw)
            .ok_or_else(|| io::Error::other("the system gave no number for the shell"))?;
        Ok(Self {
            child,
            pid,
            started: start_time(pid),
            status: None,
            has_ended: Arc::new(AtomicBool::new(false)),
        })
    }

    pub(crate) fn pid(&self) -> Pid {
        self.pid
    }

    /// Becomes true when a call of [`Running::poll`] sees the end.
    pub(crate) fn has_ended(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.has_ended)
    }

    pub(crate) fn take_stdin(&mut self) -> Option<std::process::ChildStdin> {
        self.child.stdin().take()
    }

    /// Whether the shell ended. A shell that nobody asked for its code yet keeps its number, so a signal after a `false`
    /// can reach no other program.
    pub(crate) fn is_over(&mut self) -> bool {
        self.poll().is_some()
    }

    /// Whether a signal ended the shell.
    pub(crate) fn was_killed(&self) -> bool {
        self.status.is_some_and(|status| status.signal().is_some())
    }

    /// Sends a signal to the shell alone.
    pub(crate) fn signal(&mut self, signal: Signal) {
        if !self.is_over() {
            // It can end between the two calls.
            kill_process(self.pid, signal).ok();
        }
    }

    /// The exit code, or nothing while the shell runs. A signal gives its number below zero, as in Python.
    pub(crate) fn poll(&mut self) -> Option<i32> {
        if self.status.is_none() {
            // Only a child that is gone gives an error. Python then takes 0.
            self.status = self
                .child
                .try_wait()
                .unwrap_or_else(|_| Some(ExitStatus::from_raw(0)));
        }
        let status = self.status?;
        self.has_ended.store(true, Ordering::Release);
        Some(
            status
                .code()
                .unwrap_or_else(|| -status.signal().unwrap_or_default()),
        )
    }

    /// Ends a command in the foreground and everything it started: first with a request, then by force. A program that left
    /// the group gets the second signal too.
    pub(crate) fn stop(&mut self) {
        // The list must be made before the first signal. After the end of the shell nothing leads to its programs.
        let descendants = descendants(self.pid);
        if self.is_same_leader() {
            self.stop_group(&descendants);
        }
        for program in &descendants {
            let is_in_group = getpgid(Some(program.pid)).is_ok_and(|group| group == self.pid);
            if !is_in_group {
                program.kill();
            }
        }
    }

    fn stop_group(&mut self, descendants: &[Descendant]) {
        match kill_process_group(self.pid, Signal::TERM) {
            Ok(()) => {}
            Err(Errno::SRCH) => return,
            Err(_) => return self.kill_each(descendants),
        }
        if self.waits_for_group(GRACE) || !self.is_same_leader() {
            return;
        }
        match kill_process_group(self.pid, Signal::KILL) {
            Ok(()) => {}
            Err(Errno::SRCH) => return,
            Err(_) => return self.kill_each(descendants),
        }
        self.waits_for_group(KILL_WAIT);
    }

    /// macOS refuses a signal to a group whose programs have all ended. Then each program gets its own signal.
    fn kill_each(&mut self, descendants: &[Descendant]) {
        // A program that has ended needs no signal.
        self.child.start_kill().ok();
        for program in descendants {
            program.kill();
        }
    }

    /// Waits until no program of the group is left. The end of the shell alone is not enough.
    fn waits_for_group(&mut self, limit: Duration) -> bool {
        let end = Instant::now() + limit;
        loop {
            // A shell that ended stays in the group until somebody asks for its exit code.
            self.poll();
            if test_kill_process_group(self.pid) == Err(Errno::SRCH) {
                return true;
            }
            if Instant::now() >= end {
                return false;
            }
            thread::sleep(PAUSE);
        }
    }

    /// Whether the number of the shell still belongs to it. While the group has a program, no other group gets the number.
    fn is_same_leader(&self) -> bool {
        match (self.started, start_time(self.pid)) {
            (Some(before), Some(now)) => before.abs_diff(now) <= START_DRIFT,
            _ => true,
        }
    }
}

impl Descendant {
    pub(crate) fn pid(self) -> Pid {
        self.pid
    }

    /// Whether it still runs. A program that ended stays in the list of the system until its parent asks for its code.
    pub(crate) fn is_alive(self) -> bool {
        look_up(self.pid, |process| {
            process.start_time() == self.started && process.status() != ProcessStatus::Zombie
        }) == Some(true)
    }

    pub(crate) fn signal(self, signal: Signal) {
        if start_time(self.pid) == Some(self.started) {
            // It can end between the two calls.
            kill_process(self.pid, signal).ok();
        }
    }

    fn kill(self) {
        self.signal(Signal::KILL);
    }
}

fn look_up<T>(pid: Pid, read: impl FnOnce(&sysinfo::Process) -> T) -> Option<T> {
    let pid = sysinfo::Pid::from_u32(pid.as_raw_pid().unsigned_abs());
    let mut system = System::new().ok()?;
    system.refresh_processes_specifics(
        ProcessesToUpdate::Some(&[pid]),
        false,
        ProcessRefreshKind::nothing(),
    );
    system.process(pid).map(read)
}

fn start_time(pid: Pid) -> Option<u64> {
    look_up(pid, sysinfo::Process::start_time)
}

pub(crate) fn descendants(root: Pid) -> Vec<Descendant> {
    let Ok(mut system) = System::new() else {
        return Vec::new();
    };
    system.refresh_processes_specifics(
        ProcessesToUpdate::All,
        false,
        ProcessRefreshKind::nothing(),
    );
    let mut parents = vec![root.as_raw_pid().unsigned_abs()];
    let mut found = Vec::new();
    while let Some(parent) = parents.pop() {
        for (pid, process) in system.processes() {
            let is_child = process.parent() == Some(sysinfo::Pid::from_u32(parent));
            if is_child && process.thread_kind().is_none() {
                parents.push(pid.as_u32());
                let pid = i32::try_from(pid.as_u32()).ok().and_then(Pid::from_raw);
                found.extend(pid.map(|pid| Descendant {
                    pid,
                    started: process.start_time(),
                }));
            }
        }
    }
    found
}
