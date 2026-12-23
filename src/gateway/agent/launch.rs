//! Finds the Python of the installed Hermes, and the way to start a program with it.

use std::{
    env, io,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Command,
};

/// The program that runs the agent of Hermes.
const HOST: &str = include_str!("host.py");
/// Names another program that runs an agent and sends the same lines as `host.py`.
const OTHER_AGENT: &str = "FERRMES_AGENT";
/// What a start command of Hermes does last. The part before it finds the packages of Hermes.
const LAST_STEP: &str = "runpy.run_module(";

#[derive(Debug, thiserror::Error)]
pub(in crate::gateway) enum LaunchError {
    #[error(
        "cannot find the hermes command. Install Hermes v1.0.8, because its agent answers the messages"
    )]
    NoHermes,
    #[error("cannot read {path}", path = .path.display())]
    Read { path: PathBuf, source: io::Error },
    #[error("cannot start the agent")]
    Start(#[source] io::Error),
    #[error("{path} does not say how it starts Hermes", path = .path.display())]
    NoCommand { path: PathBuf },
}

/// The command that starts the agent.
pub(super) fn command() -> Result<Command, LaunchError> {
    if let Some(agent) = env::var_os(OTHER_AGENT) {
        return Ok(Command::new(agent));
    }
    let hermes = env::var_os("PATH")
        .into_iter()
        .flat_map(|path| env::split_paths(&path).collect::<Vec<_>>())
        .map(|folder| folder.join("hermes"))
        .find(|file| is_program(file))
        .ok_or(LaunchError::NoHermes)?;
    let start = std::fs::read(&hermes).map_err(|source| LaunchError::Read {
        path: hermes.clone(),
        source,
    })?;
    let mut command = if let Some(python) = python_of_script(&start) {
        // `pip` and `uv` make a small Python script.
        let mut command = Command::new(python);
        command.args(["-c", HOST]);
        command
    } else {
        // The installer of Hermes makes a shell script, and the script can say how it starts Python.
        ask_launcher(&hermes)?
    };
    // The gateway shows the errors of the agent in its own log.
    command.env("PYTHONUNBUFFERED", "1");
    Ok(command)
}

fn is_program(file: &Path) -> bool {
    file.metadata()
        .is_ok_and(|file| file.is_file() && file.permissions().mode() & 0o111 != 0)
}

/// The Python that a script names in its first line.
fn python_of_script(script: &[u8]) -> Option<&str> {
    let first = script.split(|letter| *letter == b'\n').next()?;
    let program = str::from_utf8(first).ok()?.strip_prefix("#!")?.trim();
    let name = Path::new(program).file_name()?.to_str()?;
    name.starts_with("python").then_some(program)
}

/// Asks the script of the installer for its command, and puts the agent at the place of the `hermes` command.
fn ask_launcher(hermes: &Path) -> Result<Command, LaunchError> {
    let output = Command::new(hermes)
        .arg("--print-runtime-command")
        .output()
        .map_err(LaunchError::Start)?;
    let words: Vec<String> = serde_json::from_slice(&output.stdout).unwrap_or_default();
    host_command(&words).ok_or_else(|| LaunchError::NoCommand {
        path: hermes.to_owned(),
    })
}

fn host_command(words: &[String]) -> Option<Command> {
    let [python, options @ .., start] = words else {
        return None;
    };
    let (preparation, _) = start.rsplit_once(LAST_STEP)?;
    let mut command = Command::new(python);
    command.args(options).arg(format!("{preparation}\n{HOST}"));
    Some(command)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_script_of_pip_names_its_python() {
        let script = b"#!/opt/hermes/bin/python3\nimport sys\n";
        assert_eq!(python_of_script(script), Some("/opt/hermes/bin/python3"));
        assert_eq!(python_of_script(b"#!/bin/sh\nexec python3\n"), None);
        assert_eq!(python_of_script(b"\x7fELF"), None);
    }

    /// The words are from `runtime_command` in `hermes_cli/_launchers.py` of Hermes v1.0.8.
    #[test]
    fn the_agent_takes_the_place_of_the_hermes_command() {
        let words = [
            "/store/python3",
            "-I",
            "-c",
            "import os, sys, runpy; import hermes_bootstrap; \
             runpy.run_module('hermes_cli.main', run_name='__main__', alter_sys=True)",
        ];
        let command = host_command(&words.map(str::to_owned)).unwrap();
        assert_eq!(command.get_program(), "/store/python3");
        let words: Vec<_> = command
            .get_args()
            .map(|word| word.to_str().unwrap())
            .collect();
        let [first, second, code] = words[..] else {
            panic!("{words:?}")
        };
        assert_eq!([first, second], ["-I", "-c"]);
        assert_eq!(
            code,
            format!("import os, sys, runpy; import hermes_bootstrap; \n{HOST}")
        );
    }
}
