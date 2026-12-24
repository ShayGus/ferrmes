//! Finds the Python of the installed Hermes, and the way to start the `hermes` command with it.

use std::{
    env,
    ffi::OsString,
    io,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Command,
};

use serde_json::json;

const START: &str = include_str!("python/start.py");
/// What a start command of Hermes does last. The part before it finds the packages of Hermes.
const LAST_STEP: &str = "runpy.run_module(";
/// The variable with the path of the `hermes` command, from `swap/ferrmes_swap.py`.
const HERMES: &str = "FERRMES_HERMES";
/// The variable that says that this Python already belongs to ferrmes. Without it, a swapped Hermes would start
/// ferrmes again.
const BEHIND_FERRMES: &str = "FERRMES_GATEWAY";

#[derive(Debug, thiserror::Error)]
pub enum LaunchError {
    #[error(
        "cannot find the hermes command. Install Hermes v1.0.8, because ferrmes still needs its Python code"
    )]
    NoHermes,
    #[error("cannot read {path}", path = .path.display())]
    Read { path: PathBuf, source: io::Error },
    #[error("cannot start {path}", path = .path.display())]
    Ask { path: PathBuf, source: io::Error },
    #[error("{path} does not say how it starts Hermes", path = .path.display())]
    NoCommand { path: PathBuf },
}

/// How Python starts, and the Python code that then runs the `hermes` command.
#[derive(Debug)]
pub struct Launch {
    pub command: Command,
    pub start: String,
}

/// Starts `hermes` with these arguments.
pub fn command(arguments: Vec<OsString>) -> Result<Launch, LaunchError> {
    let hermes = hermes()?;
    let mut launch = match python_of_script(&read(&hermes)?) {
        // `pip` and `uv` make a small Python script.
        Some(python) => run_script(python, &hermes),
        // The installer of Hermes makes a shell script, and the script can say how it starts Python.
        None => in_parts(&ask_launcher(&hermes)?).ok_or(LaunchError::NoCommand { path: hermes })?,
    };
    launch
        .command
        .args(arguments)
        .env_remove(HERMES)
        .env(BEHIND_FERRMES, "1");
    Ok(launch)
}

/// Starts `hermes` with these arguments and with its own gateway.
pub fn own_gateway(arguments: Vec<OsString>) -> Result<Command, LaunchError> {
    let mut command = Command::new(hermes()?);
    command
        .args(arguments)
        .env_remove(HERMES)
        .env(BEHIND_FERRMES, "1");
    Ok(command)
}

/// The path of the `hermes` command: the one that `ferrmes swap on` found, or the first one in `PATH`.
pub fn hermes() -> Result<PathBuf, LaunchError> {
    if let Some(hermes) = env::var_os(HERMES) {
        return Ok(hermes.into());
    }
    env::var_os("PATH")
        .into_iter()
        .flat_map(|path| env::split_paths(&path).collect::<Vec<_>>())
        .map(|folder| folder.join("hermes"))
        .find(|file| is_program(file))
        .ok_or(LaunchError::NoHermes)
}

/// Starts the Python that this `hermes` starts, but with other code.
pub fn python(hermes: &Path, code: &str) -> Result<Command, LaunchError> {
    let python = match python_of_script(&read(hermes)?) {
        Some(python) => python.to_owned(),
        None => ask_launcher(hermes)?.swap_remove(0),
    };
    let mut command = Command::new(python);
    // Without the settings and the folder of the person, only the installation counts.
    command.args(["-I", "-c", code]);
    Ok(command)
}

fn read(hermes: &Path) -> Result<Vec<u8>, LaunchError> {
    std::fs::read(hermes).map_err(|source| LaunchError::Read {
        path: hermes.to_owned(),
        source,
    })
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

/// Starts a Python script as the `hermes` command of `pip`.
pub fn run_script(python: &str, script: &Path) -> Launch {
    let mut command = Command::new(python);
    // Without `-P`, Python takes modules from the folder in which the person is.
    command.args(["-P", "-c", START]);
    let path = json!(script);
    Launch {
        command,
        start: format!("import runpy; runpy.run_path({path}, run_name='__main__')"),
    }
}

/// Asks the script of the installer for its command. The answer has at least the path of Python.
fn ask_launcher(hermes: &Path) -> Result<Vec<String>, LaunchError> {
    let output = Command::new(hermes)
        .arg("--print-runtime-command")
        .output()
        .map_err(|source| LaunchError::Ask {
            path: hermes.to_owned(),
            source,
        })?;
    let words: Vec<String> = serde_json::from_slice(&output.stdout).unwrap_or_default();
    if words.is_empty() {
        return Err(LaunchError::NoCommand {
            path: hermes.to_owned(),
        });
    }
    Ok(words)
}

/// Puts `start.py` before the last step of this command.
fn in_parts(words: &[String]) -> Option<Launch> {
    let [python, options @ .., code] = words else {
        return None;
    };
    let (preparation, last) = code.rsplit_once(LAST_STEP)?;
    let mut command = Command::new(python);
    command.args(options).arg(format!("{preparation}\n{START}"));
    Some(Launch {
        command,
        start: format!("import runpy; {LAST_STEP}{last}"),
    })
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
    fn the_hermes_command_waits_until_ferrmes_is_ready() {
        let words = [
            "/store/python3",
            "-I",
            "-c",
            "import os, sys, runpy; import hermes_bootstrap; \
             runpy.run_module('hermes_cli.main', run_name='__main__', alter_sys=True)",
        ];
        let Launch { command, start } = in_parts(&words.map(str::to_owned)).unwrap();
        assert_eq!(command.get_program(), "/store/python3");
        let words: Vec<_> = command
            .get_args()
            .map(|word| word.to_str().unwrap())
            .collect();
        let code = format!("import os, sys, runpy; import hermes_bootstrap; \n{START}");
        assert_eq!(words, ["-I", "-c", &code]);
        assert_eq!(
            start,
            "import runpy; runpy.run_module('hermes_cli.main', run_name='__main__', alter_sys=True)"
        );
    }
}
