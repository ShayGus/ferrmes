//! The Python program with the agent: how it starts, and how the lines go to it and come from it.

use std::{
    io,
    os::{
        fd::OwnedFd,
        unix::{net::UnixStream as Socket, process::parent_id},
    },
    process::{self, Stdio},
};

use ferrmes_objects::World;
use ferrmes_stdlib::environ;
use serde_json::{Map, Value, json};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines},
    net::{
        UnixStream,
        unix::{OwnedReadHalf, OwnedWriteHalf},
    },
    process::{Child, Command},
};

use crate::{
    contexts::variable,
    launch::{Launch, LaunchError},
    names,
};

/// The Python code. The last module has the function `main`.
const PYTHON: [(&str, &str); 3] = [
    ("ferrmes_wire", ferrmes_base::rules::PYTHON[0].1),
    ("ferrmes_line", include_str!("python/line.py")),
    ("ferrmes_agent", include_str!("python/agent.py")),
];

#[derive(Debug, thiserror::Error)]
pub enum ProgramError {
    #[error(transparent)]
    Launch(#[from] LaunchError),
    #[error("cannot connect to the Python program of Hermes")]
    Connect(#[source] io::Error),
    #[error("cannot start the Python program of Hermes")]
    Start(#[source] io::Error),
    #[error("nobody knows how the Python program of Hermes ended")]
    End(#[source] io::Error),
}

/// What the program does after its start.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Work {
    /// It runs the `hermes` command, up to the start of the gateway.
    Command,
    /// It only answers.
    Answers,
}

/// A program that started.
pub(crate) struct Program {
    pub(crate) child: Child,
    pub(crate) input: Lines<BufReader<OwnedReadHalf>>,
    pub(crate) output: OwnedWriteHalf,
}

/// Starts the Python of the installed Hermes.
pub(crate) async fn start(
    launch: Launch,
    work: Work,
    world: &World,
) -> Result<Program, ProgramError> {
    let Launch { mut command, start } = launch;
    let start = (work == Work::Command).then_some(start);
    let (ours, theirs) = Socket::pair().map_err(ProgramError::Connect)?;
    ours.set_nonblocking(true).map_err(ProgramError::Connect)?;
    let ours = UnixStream::from_std(ours).map_err(ProgramError::Connect)?;
    // The gateway can have another environment than its process.
    let changes: Vec<_> = command
        .get_envs()
        .map(|(name, value)| (name.to_owned(), value.map(ToOwned::to_owned)))
        .collect();
    command.env_clear().envs(environ::all());
    for (name, value) in changes {
        match value {
            Some(value) => command.env(name, value),
            None => command.env_remove(name),
        };
    }
    let child = Command::from(command)
        .stdin(Stdio::from(OwnedFd::from(theirs)))
        // Ctrl-C in a terminal goes to a whole group. The gateway gets it, and it says what the agent must do.
        .process_group(0)
        .spawn()
        .map_err(ProgramError::Start)?;
    let (input, mut output) = ours.into_split();
    // A module that is not in Rust yet has its variables only in Python.
    let variables: Map<_, _> = names::VARIABLES
        .iter()
        .filter(|(name, _)| variable(name, world).is_some())
        .map(|(name, place)| ((*name).to_owned(), Value::from(*place)))
        .collect();
    // The program asks Rust only for what Rust has.
    let own = |names: &[&'static str]| -> Vec<_> {
        let names = names.iter().copied();
        names.filter(|name| world.is_owner_of(name)).collect()
    };
    let first = json!({
        "python": PYTHON, "pid": process::id(), "parent": parent_id(), "start": start,
        "ask": own(names::ASK), "state": own(names::STATE), "variables": variables, "marks": names::MARKS,
    });
    let line = format!("{first}\n");
    output
        .write_all(line.as_bytes())
        .await
        .map_err(ProgramError::Connect)?;
    let input = BufReader::new(input).lines();
    Ok(Program {
        child,
        input,
        output,
    })
}
