//! The Python program of the installed Hermes, which still does what Rust does not do yet.
//!
//! ferrmes and this program are one gateway. ferrmes is the process that others know, and it answers the calls of the
//! functions that it has. The program runs the original `hermes gateway run`, see `program/host.py`.

pub(super) mod launch;

use std::{
    collections::HashMap,
    env,
    ffi::OsString,
    io,
    os::{
        fd::{AsRawFd, OwnedFd},
        unix::{net::UnixStream as Socket, process::parent_id},
    },
    process::{self, ExitStatus, Stdio},
};

use rustix::{
    io::{FdFlags, fcntl_setfd},
    process::{Pid, Signal, kill_process},
};
use serde_json::{Value, json};
use tokio::{
    process::Command,
    signal::unix::{SignalKind, signal},
    sync::mpsc,
};

use super::pieces;
use super::rules::{PYTHON, Rules, Which, channel, values::SECRET};
use launch::{Launch, LaunchError};

const HOST: &str = include_str!("program/host.py");
/// The modules of the gateway of Hermes v1.0.8, each with a check sum. `test-kit/pieces.py` writes it.
const SUMS: &str = include_str!("program/hermes.tsv");
/// So many threads of Python can ask Rust at the same time in the short way. The others take the long way.
const CHANNELS: usize = 8;
/// With this variable, Rust does the work of all functions that it has. It is for the check of them.
const ALL_FUNCTIONS: &str = "FERRMES_ALL_FUNCTIONS";

#[derive(Debug, thiserror::Error)]
pub(super) enum ProgramError {
    #[error(transparent)]
    Launch(#[from] LaunchError),
    #[error("cannot connect to the Python program of Hermes")]
    Connect(#[source] io::Error),
    #[error("cannot start the Python program of Hermes")]
    Start(#[source] io::Error),
    #[error("cannot listen for the signals")]
    Signals(#[source] io::Error),
    #[error("nobody knows how the Python program of Hermes ended")]
    End(#[source] io::Error),
}

/// Runs `hermes` with these arguments until it ends.
pub(super) async fn run(arguments: Vec<OsString>) -> Result<ExitStatus, ProgramError> {
    let Launch { command, start } = launch::command(arguments)?;
    let (ours, theirs) = Socket::pair().map_err(ProgramError::Connect)?;
    let channels: Vec<(Socket, Socket)> = (0..CHANNELS)
        .map(|_| Socket::pair())
        .collect::<io::Result<_>>()
        .map_err(ProgramError::Connect)?;
    for (_, theirs) in &channels {
        // The program gets it with its number. Python closes it for the children of the program.
        fcntl_setfd(theirs, FdFlags::empty())
            .map_err(|error| ProgramError::Connect(error.into()))?;
    }
    let mut program = Command::from(command)
        .stdin(Stdio::from(OwnedFd::from(theirs)))
        // Ctrl-C in a terminal goes to a whole group. The program gets it from `pass_signals`, one time.
        .process_group(0)
        .spawn()
        .map_err(ProgramError::Start)?;
    let (to_program, lines) = mpsc::unbounded_channel();
    let rules = Rules::new(pieces::of_gateway(), move |message: &Value| {
        // Nobody waits for the answer when the program has ended.
        to_program.send(message.to_string()).ok();
    });
    let numbers: Vec<_> = channels.iter().map(|(_, it)| it.as_raw_fd()).collect();
    for (ours, _) in channels {
        channel::open(&rules, ours).map_err(ProgramError::Connect)?;
    }
    let which = if env::var_os(ALL_FUNCTIONS).is_some() {
        Which::All
    } else {
        Which::Useful
    };
    let python = [&PYTHON[..], &[("ferrmes_host", HOST)]].concat();
    let first = json!({
        "python": python, "table": rules.table(which), "sums": sums(), "start": start, "channels": numbers,
        "pid": process::id(), "parent": parent_id(), "secret": *SECRET,
    });
    let serving = tokio::spawn(channel::serve(ours, rules, Some(first.to_string()), lines));
    let pid = program
        .id()
        .and_then(|id| Pid::from_raw(id.try_into().ok()?));
    let end = tokio::select! {
        problem = pass_signals(pid) => Err(problem),
        end = program.wait() => end.map_err(ProgramError::End),
    };
    serving.abort();
    end
}

fn sums() -> HashMap<&'static str, &'static str> {
    SUMS.lines()
        .filter_map(|line| line.split_once('\t'))
        .collect()
}

/// Gives each signal to the program, which does what Hermes does with it. It returns only a problem.
///
/// The signals come here after the start of the program. So a signal that `nohup` or a shell switched off is also
/// switched off for the program.
async fn pass_signals(program: Option<Pid>) -> ProgramError {
    let (seen, mut signals) = mpsc::unbounded_channel();
    for number in [
        Signal::HUP,
        Signal::INT,
        Signal::QUIT,
        Signal::USR1,
        Signal::USR2,
        Signal::TERM,
    ] {
        let mut stream = match signal(SignalKind::from_raw(number.as_raw())) {
            Ok(stream) => stream,
            Err(error) => return ProgramError::Signals(error),
        };
        let seen = seen.clone();
        tokio::spawn(
            async move { while stream.recv().await.is_some() && seen.send(number).is_ok() {} },
        );
    }
    loop {
        let (Some(number), Some(pid)) = (signals.recv().await, program) else {
            // Only the end of the program can come now, and `run` waits for it.
            return std::future::pending().await;
        };
        if let Err(error) = kill_process(pid, number) {
            tracing::error!(%error, ?number, "the Python program of Hermes did not get a signal");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_module_with_a_rule_has_a_sum() {
        let table = Rules::new(pieces::of_gateway(), |_| {}).table(Which::All);
        let sums = sums();
        for name in table.as_object().unwrap().keys() {
            let (module, _) = name.split_once(':').unwrap();
            assert!(sums.contains_key(module), "{module}");
        }
    }
}
