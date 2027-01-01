use std::{collections::BTreeMap, path::Path, sync::Arc, thread};

use pyo3::{exceptions::PyRuntimeError, prelude::*};
use tokio::sync::oneshot;

use crate::{
    python::{Loader, PluginError, no_new_thread},
    turn::Call,
    value::PythonText,
};

/// A slash command that a plugin has for the chats, with the last registration of its name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginCommand {
    /// Without the `/`, in small letters.
    pub name: String,
    /// `None` when the plugin gives another value than a text.
    pub description: Option<String>,
    /// What to write after the name, such as `<file>`. Empty when the plugin does not say it.
    pub args_hint: String,
    /// It runs while a turn of the chat runs. The others wait for the end of the turn.
    pub runs_beside_turn: bool,
}

impl<'py> FromPyObject<'_, 'py> for PluginCommand {
    type Error = PyErr;

    fn extract(command: Borrowed<'_, 'py, PyAny>) -> PyResult<Self> {
        let (name, description, args_hint, runs_beside_turn) =
            command.extract::<(String, Option<PythonText>, PythonText, bool)>()?;
        Ok(Self {
            name,
            description: description.map(|PythonText(text)| text.to_string()),
            args_hint: args_hint.0.to_string(),
            runs_beside_turn,
        })
    }
}

/// The message that calls the command of a plugin.
#[derive(Clone, Debug)]
pub struct CommandCall {
    /// The name as the plugin registered it.
    pub name: String,
    /// The text after the name.
    pub arguments: String,
    /// The place and the writer of the message as JSON, as `state.db` has them.
    pub source: String,
    /// The `HERMES_SESSION_*` of the message.
    pub variables: BTreeMap<String, String>,
}

impl Loader {
    /// The commands of the plugins of this home, in the order of their registration. The first call can wait for the search
    /// that the gateway began at its start.
    ///
    /// # Errors
    ///
    /// Returns an error when the search for the plugins fails.
    pub fn commands(&self, home: &Path) -> Result<Vec<PluginCommand>, PluginError> {
        Python::attach(|python| {
            let commands = self.commands.call_method1(python, "listed", (home,))?;
            Ok(commands.extract(python)?)
        })
    }

    /// Calls the function of a command, and returns its answer for the chat. The function gets a thread of its own. When the
    /// future is dropped before its end, an `async` function gets a `CancelledError`, and another one works on for nobody.
    ///
    /// # Errors
    ///
    /// Returns the error of the function. A `SystemExit` and a `KeyboardInterrupt` have to end the gateway: see
    /// [`PluginError::is_exit`].
    pub async fn run_command(
        &self,
        home: &Path,
        call: CommandCall,
    ) -> Result<Option<String>, PluginError> {
        let (begun, run) = oneshot::channel();
        let (ended, answer) = oneshot::channel();
        let (module, home) = (Arc::clone(&self.commands), home.to_owned());
        let work = move || {
            Python::attach(|python| {
                let run = match begin(module.bind(python), &home, call) {
                    Ok(run) => run,
                    Err(error) => return drop(ended.send(Err(error))),
                };
                // Without a caller nobody could cancel it.
                if begun.send(run.clone().unbind()).is_ok() {
                    drop(ended.send(answer_of(&run)));
                }
            });
        };
        thread::Builder::new()
            .spawn(work)
            .map_err(|_| no_new_thread())?;
        let mut call = Call(run.await.ok());
        let answer = answer.await;
        // Nothing is left to cancel.
        call.0 = None;
        let lost = |_| PyRuntimeError::new_err("the thread of the command ended without an answer");
        Ok(answer.map_err(lost)??)
    }
}

fn begin<'py>(
    module: &Bound<'py, PyModule>,
    home: &Path,
    call: CommandCall,
) -> PyResult<Bound<'py, PyAny>> {
    let CommandCall {
        name,
        arguments,
        source,
        variables,
    } = call;
    module.call_method1("Run", (home, name, arguments, source, variables))
}

fn answer_of(run: &Bound<'_, PyAny>) -> PyResult<Option<String>> {
    let answer: Option<PythonText> = run.call_method0("run")?.extract()?;
    Ok(answer.map(|PythonText(text)| text.to_string()))
}
