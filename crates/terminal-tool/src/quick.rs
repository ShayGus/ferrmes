//! A shell command that the settings give a name (`quick_commands`), so that a person can call it from a chat.
//!
//! The rules are copied from `gateway/run_inbound_hooks.py` of Hermes Agent v1.0.8 (MIT, see `test-kit/HERMES-LICENSE`).

use std::collections::HashMap;
use std::ffi::OsString;
use std::io::{self, Read};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use tokio::sync::oneshot;
use tokio::task::spawn_blocking;
use tokio::time::{sleep, timeout};

use crate::child_env::{KeyRules, Place, command_env};
use crate::errors::of_start;
use crate::host::{EnvMap, Host};
use crate::processes::Running;
use crate::terminal::TerminalTool;

const SHELL: &str = "/bin/sh";
/// The starts of the names that a turn gives to its commands.
const OF_A_TURN: [&str; 5] = [
    "HERMES_TURN_LINEAGE",
    "HERMES_SESSION_",
    "HERMES_UI_SESSION_ID",
    "HERMES_CRON_SESSION",
    "HERMES_CRON_AUTO_DELIVER_",
];
const LIMIT: Duration = Duration::from_secs(30);
const PAUSE: Duration = Duration::from_millis(10);

/// What a command of the settings gave.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum QuickEnd {
    /// The bytes of stdout, or those of stderr when stdout is empty. The exit code does not count.
    Output(Vec<u8>),
    TimedOut,
    /// Why it did not start, in the words of Python.
    Failed(String),
}

/// A command whose output has not ended. The end of this value kills it.
struct Unfinished(Option<Running>);

impl Drop for Unfinished {
    fn drop(&mut self) {
        let Some(mut shell) = self.0.take() else {
            return;
        };
        shell.kill();
        // A busy system can take long to end it. Other work must not wait for that.
        drop(thread::Builder::new().spawn(move || shell.wait_after_kill()));
    }
}

impl TerminalTool {
    /// Runs `sh -c` with these words in the folder of the program, and waits until nobody can write to its output any more.
    /// The environment has no key of Hermes and no name of a chat. After 30 seconds, and when the caller drops the future,
    /// the command and all that it started are killed.
    pub async fn run_quick(&self, words: Vec<String>) -> QuickEnd {
        let host = Arc::clone(&self.host);
        // It reads the settings.
        let host = match spawn_blocking(move || host(None)).await {
            Ok(host) => host,
            Err(problem) => return QuickEnd::Failed(problem.to_string()),
        };
        let mut shell = match self.start_quick(&host, &words) {
            Ok(shell) => shell,
            Err(problem) => return QuickEnd::Failed(problem.to_string()),
        };
        let output = read_apart(shell.take_stdout());
        let errors = read_apart(shell.take_stderr());
        // No wait before this value, so each drop of the future finds the shell.
        let mut command = Unfinished(Some(shell));
        let end = async {
            let (output, errors) = (output.await, errors.await);
            while command.0.as_mut().is_some_and(|shell| !shell.is_over()) {
                sleep(PAUSE).await;
            }
            let output = output.unwrap_or_default();
            if output.is_empty() {
                errors.unwrap_or_default()
            } else {
                output
            }
        };
        let Ok(output) = timeout(LIMIT, end).await else {
            return QuickEnd::TimedOut;
        };
        command.0 = None;
        QuickEnd::Output(output)
    }

    /// The environment of a program that the settings name: no key of Hermes and no name of a chat. It reads the settings.
    ///
    /// # Errors
    ///
    /// If the computer does not tell the home folder of the user.
    pub fn environment_for_settings(&self) -> io::Result<HashMap<OsString, OsString>> {
        let env = self.quick_env(&(self.host)(None))?;
        Ok(env.into_iter().collect())
    }

    fn quick_env(&self, host: &Host) -> io::Result<EnvMap> {
        let keys = KeyRules::new(host, &self.passthrough);
        let mut env = command_env(host, &keys, Place::Background)?;
        // No turn of a chat starts this command, and what the variables say about a chat around this program is not true
        // for it.
        env.retain(|name, _| {
            let name = name.to_string_lossy();
            !OF_A_TURN.iter().any(|start| name.starts_with(start))
        });
        Ok(env)
    }

    fn start_quick(&self, host: &Host, words: &[String]) -> io::Result<Running> {
        let env = self.quick_env(host)?;
        let mut command = Command::new(SHELL);
        command.arg("-c").args(words).env_clear().envs(&env);
        command.stdout(Stdio::piped()).stderr(Stdio::piped());
        Running::start(command).map_err(|problem| of_start(&problem, Path::new(SHELL)))
    }
}

/// Reads in a thread of its own, which ends when no program has the pipe any more.
fn read_apart(pipe: Option<impl Read + Send + 'static>) -> oneshot::Receiver<Vec<u8>> {
    let (sender, receiver) = oneshot::channel();
    // Without a thread the receiver gives nothing, as for a command that writes nothing.
    drop(thread::Builder::new().spawn(move || {
        let mut read = Vec::new();
        if let Some(mut pipe) = pipe {
            // What came before an error counts.
            pipe.read_to_end(&mut read).ok();
        }
        // The caller can be gone.
        drop(sender.send(read));
    }));
    receiver
}
