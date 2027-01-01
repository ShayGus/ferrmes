use std::{
    path::Path,
    sync::{Mutex, PoisonError},
    thread,
};

use pyo3::{
    exceptions::PyRuntimeError,
    prelude::*,
    types::{PyCFunction, PyDict, PyTuple},
};
use tokio::sync::oneshot;

use crate::python::{Loader, PluginError};

/// The calls into the plugins of one home for one turn, such as the answer to a message.
///
/// All calls of a turn share the context variables of Python (`contextvars`): a value that a plugin sets in one call is
/// there in each later one. Two calls cannot run at the same time. Another thread takes a [`copy`](Self::copy). A call can
/// begin inside another one, from a function that got it from here.
///
/// The values for a plugin are objects of Python, and each function gets the same object. A plugin can keep it and change
/// it for the next function.
#[derive(Debug)]
pub struct Turn(Py<PyAny>);

impl Loader {
    /// Begins a turn. Its first call searches for the plugins of this home if nobody did before.
    ///
    /// # Errors
    ///
    /// Returns an error when the own code in Python fails.
    pub fn turn(&self, home: &Path) -> Result<Turn, PluginError> {
        Python::attach(|python| {
            let turn = module(python)?
                .getattr("Turn")?
                .call1((home.as_os_str(),))?;
            Ok(Turn(turn.unbind()))
        })
    }
}

impl Turn {
    /// The same turn for another thread. Its context variables have the values of now, and later changes stay in one of the
    /// two.
    ///
    /// # Errors
    ///
    /// Returns an error when the own code in Python fails.
    pub fn copy(&self) -> Result<Self, PluginError> {
        Python::attach(|python| Ok(Self(self.0.call_method0(python, "copy")?)))
    }

    /// Calls the functions of a hook, and returns their answers in the order of the functions. A function that returns
    /// `None` gives no answer, and neither does one that fails: its error is only in the log. For `pre_tool_call` such an
    /// error is the answer that blocks the tool. A function gets only those `values` that it asks for.
    ///
    /// # Errors
    ///
    /// Returns an error when a plugin raises `KeyboardInterrupt`, and when the search for the plugins fails.
    pub fn invoke_hook<'py>(
        &self,
        hook: &str,
        values: &Bound<'py, PyDict>,
    ) -> Result<Vec<Bound<'py, PyAny>>, PluginError> {
        let function = module(values.py())?.getattr("invoke_hook")?;
        Ok(self.call(&function, (hook,), Some(values))?.extract()?)
    }

    /// Does the same as [`invoke_hook`](Self::invoke_hook), and an `async` function runs on this event loop, which another
    /// thread has to run. The call starts at once. The future ends with the answers, and needs no Python for it. When it
    /// is dropped before, the function gets a `CancelledError`, and the drop does not wait for Python either.
    ///
    /// # Errors
    ///
    /// Returns an error when the event loop is closed. The future has the other errors.
    pub fn ainvoke_hook<'py>(
        &self,
        event_loop: &Bound<'py, PyAny>,
        hook: &str,
        values: &Bound<'py, PyDict>,
    ) -> Result<impl Future<Output = Result<Vec<Py<PyAny>>, PluginError>> + Send + use<>, PluginError>
    {
        let python = values.py();
        let function = module(python)?.getattr("ainvoke_hook")?;
        let answers = self
            .0
            .bind(python)
            .call_method1("start", (event_loop, function, (hook,), values))?;
        let (sender, receiver) = oneshot::channel();
        let sender = Mutex::new(Some(sender));
        let done = move |arguments: &Bound<'_, PyTuple>, _: Option<&Bound<'_, PyDict>>| {
            let answers = arguments
                .get_item(0)?
                .call_method0("result")
                .and_then(|answers| answers.extract::<Vec<Py<PyAny>>>());
            let sender = sender.lock().unwrap_or_else(PoisonError::into_inner).take();
            if let Some(sender) = sender {
                // The caller can be gone.
                drop(sender.send(answers));
            }
            Ok::<_, PyErr>(())
        };
        let done = PyCFunction::new_closure(python, None, None, done)?;
        answers.call_method1("add_done_callback", (done,))?;
        let call = Call(Some(answers.unbind()));
        Ok(async move {
            let mut call = call;
            let answers = receiver.await;
            // Nothing is left to cancel.
            call.0 = None;
            let ended = |_| PyRuntimeError::new_err("the event loop ended before the hook");
            Ok(answers.map_err(ended)??)
        })
    }

    /// Whether a plugin has a function for this hook.
    ///
    /// # Errors
    ///
    /// Returns an error when the search for the plugins fails.
    pub fn has_hook(&self, hook: &str) -> Result<bool, PluginError> {
        self.ask("has_hook", hook)
    }

    /// Whether a plugin has middleware of this kind.
    ///
    /// # Errors
    ///
    /// Returns an error when the search for the plugins fails.
    pub fn has_middleware(&self, kind: &str) -> Result<bool, PluginError> {
        self.ask("has_middleware", kind)
    }

    /// Whether the plugins are loaded and none has a function for this hook. It does not search and does not wait for a
    /// search. Until one has ended, the answer is false.
    ///
    /// # Errors
    ///
    /// Returns an error when the own code in Python fails.
    pub fn hook_unused_nowait(&self, hook: &str) -> Result<bool, PluginError> {
        self.ask("hook_unused_nowait", hook)
    }

    /// Calls a function of Python in this turn, such as `run_tool_execution_middleware` of `hermes_cli.middleware`.
    ///
    /// # Errors
    ///
    /// Returns the error of the function.
    pub fn call<'py>(
        &self,
        function: &Bound<'py, PyAny>,
        arguments: impl IntoPyObject<'py, Target = PyTuple>,
        values: Option<&Bound<'py, PyDict>>,
    ) -> Result<Bound<'py, PyAny>, PluginError> {
        let turn = self.0.bind(function.py());
        Ok(turn.call_method1("run", (function, arguments, values))?)
    }

    fn ask(&self, function: &str, name: &str) -> Result<bool, PluginError> {
        Python::attach(|python| {
            let function = module(python)?.getattr(function)?;
            Ok(self.call(&function, (name,), None)?.extract()?)
        })
    }
}

/// A call that has not ended. The `cancel` of its object stops it.
pub(crate) struct Call(pub(crate) Option<Py<PyAny>>);

impl Drop for Call {
    fn drop(&mut self) {
        let Some(call) = self.0.take() else {
            return;
        };
        let cancel = move || {
            Python::attach(|python| {
                if let Err(error) = call.call_method0(python, "cancel") {
                    error.print(python);
                }
            });
        };
        // A plugin can hold Python for a long time, and this can be a thread of the async runtime. Without another thread
        // the function runs to its end, and nobody gets its answer.
        drop(thread::Builder::new().spawn(cancel));
    }
}

fn module(python: Python<'_>) -> PyResult<Bound<'_, PyModule>> {
    python.import("ferrmes_plugin_turn")
}
