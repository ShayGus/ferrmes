//! The Python program of the installed Hermes, which still does what Rust does not do yet.
//!
//! ferrmes and this program are one gateway. ferrmes is the process that others know, and it answers the calls of the
//! functions that it has. The program runs the original `hermes gateway run`, see `program/host.py`.

mod launch;

use std::{
    ffi::OsString,
    io,
    os::{
        fd::OwnedFd,
        unix::{net::UnixStream as Socket, process::parent_id},
    },
    process::{self, ExitStatus, Stdio},
};

use rustix::process::{Pid, Signal, kill_process};
use serde_json::{Value, json, value::RawValue};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::{
        UnixStream,
        unix::{OwnedReadHalf, OwnedWriteHalf},
    },
    process::Command,
    signal::unix::{SignalKind, signal},
    sync::mpsc,
};

use super::rules::{PIECES, PYTHON, Rules};
use launch::{Launch, LaunchError};

const HOST: &str = include_str!("program/host.py");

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
    ours.set_nonblocking(true).map_err(ProgramError::Connect)?;
    let (input, output) = UnixStream::from_std(ours)
        .map_err(ProgramError::Connect)?
        .into_split();
    let mut program = Command::from(command)
        .stdin(Stdio::from(OwnedFd::from(theirs)))
        // Ctrl-C in a terminal goes to a whole group. The program gets it from `pass_signals`, one time.
        .process_group(0)
        .spawn()
        .map_err(ProgramError::Start)?;
    let (to_program, lines) = mpsc::unbounded_channel();
    let rules = Rules::new(PIECES, move |message: &Value| {
        // Nobody waits for the answer when the program has ended.
        to_program.send(message.to_string()).ok();
    });
    let python = [&PYTHON[..], &[("ferrmes_host", HOST)]].concat();
    let first = json!({
        "python": python, "table": rules.table(), "start": start,
        "pid": process::id(), "parent": parent_id(),
    });
    let writing = tokio::spawn(write(output, first.to_string(), lines));
    let reading = tokio::spawn(read(input, move |message| rules.receive(message)));
    let pid = program
        .id()
        .and_then(|id| Pid::from_raw(id.try_into().ok()?));
    let end = tokio::select! {
        problem = pass_signals(pid) => Err(problem),
        end = program.wait() => end.map_err(ProgramError::End),
    };
    writing.abort();
    reading.abort();
    end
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

async fn write(
    mut output: OwnedWriteHalf,
    first: String,
    mut lines: mpsc::UnboundedReceiver<String>,
) -> io::Result<()> {
    let mut next = Some(first);
    while let Some(mut line) = next {
        line.push('\n');
        output.write_all(line.as_bytes()).await?;
        next = lines.recv().await;
    }
    Ok(())
}

/// Takes the lines of the program in their order.
async fn read(input: OwnedReadHalf, receive: impl Fn(&RawValue)) {
    let mut lines = BufReader::new(input).lines();
    while let Ok(Some(line)) = lines.next_line().await {
        match serde_json::from_str(&line) {
            Ok(message) => receive(message),
            Err(error) => {
                tracing::error!(%error, "the Python program of Hermes sent a line that is not JSON");
            }
        }
    }
}
